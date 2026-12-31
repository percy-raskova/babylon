use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart, UsDependency};
use babylon_kernel::H3CellId;
use babylon_material_circuit::WantTier;
use babylon_material_circuit::{CommodityKind, HouseholdNeedBasis, ServiceStage};
use babylon_persistence::economic_catalog::SourceArtifactKind;
use babylon_persistence::national_economy;
use babylon_persistence::national_economy::{
    GameGoodsWay, GameHandling, GameLuxuryScale, GameMachines, GameMapBasis, GameMechanization,
    GamePlaceGrant, GameProcurement, GameProfileWage, GameProgramRecipients, GameProgramTerms,
    GameWages, NationalGamePolicy, NationalGamePolicyError, MAX_POLICY_BYTES,
    MAX_POLICY_BYTES_SCHEMA_8,
};
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use std::collections::{BTreeMap, BTreeSet};

const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../content/scenarios/national/defines.toml"
));

#[test]
fn captured_collection_default_and_cap_are_explicit_positive_terms_without_extra_treasury() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("national policy");
    assert_eq!(policy.organizer.collection_initial_cash_micros, 280_000_000);
    assert_eq!(
        policy.organizer.collection_maximum_cash_micros,
        1_450_000_000
    );
    assert_eq!(policy.aid.organization_opening_cash_micros, 1_000_000);
    for amount in [0_i128, -1, 1_450_000_001, i128::MAX] {
        let changed = SOURCE.replace(
            "collection_initial_cash_micros = 280000000",
            &format!("collection_initial_cash_micros = {amount}"),
        );
        assert_ne!(changed, SOURCE);
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
    let missing = SOURCE.replace("collection_initial_cash_micros = 280000000\n", "");
    assert!(NationalGamePolicy::parse(&missing).is_err());
}

#[test]
fn captured_aid_has_independent_bounded_defaults_without_extra_treasury() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("captured national terms");
    assert_eq!(policy.aid.maximum_quantity, 4);
    assert_eq!(policy.aid.maximum_cash_micros, 1_450_000_000);
    assert_eq!(policy.aid.initial_food_quantity, 1);
    assert_eq!(policy.aid.initial_cash_micros, 0);
    assert_eq!(policy.aid.organization_opening_cash_micros, 1_000_000);
    for amount in [-1_i128, 1_450_000_001] {
        let changed = SOURCE.replace(
            "initial_cash_micros = 0",
            &format!("initial_cash_micros = {amount}"),
        );
        assert_ne!(changed, SOURCE);
        assert_eq!(
            NationalGamePolicy::parse(&changed),
            Err(NationalGamePolicyError::Shape)
        );
    }
    for term in [
        "maximum_cash_micros = 1450000000\n",
        "initial_cash_micros = 0\n",
        "local_cash_receiving_consent = \"accept\"\n",
    ] {
        let changed = SOURCE.replace(term, "");
        assert_ne!(changed, SOURCE);
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

#[test]
fn household_time_policy_is_captured_separately_from_wages_and_population() {
    let policy = NationalGamePolicy::parse(SOURCE)
        .expect("the authored literal parses as the declared type");
    let time = &policy.household_time;
    assert_eq!(time.hours_per_eligible_person, 224);
    assert!(time.hours_per_eligible_person >= policy.work_hours_per_person);
    assert_eq!(time.ordinary_protected_hours_per_household, 32);
    assert_eq!(time.ordinary_provisioning_hours_per_household, 64);
    assert_eq!(time.collective_protected_hours_per_person, 32);
    assert_eq!(time.collective_provisioning_hours_per_person, 64);
    assert_eq!(time.external_eligible_persons_bps, Some(8_000));
    assert_eq!(time.unmet_hours_per_unit["food"], 20);
    assert_eq!(time.unmet_hours_per_unit.len(), 1);
    let captured = NationalGamePolicy::from_captured_bytes(SOURCE.as_bytes())
        .expect("the captured bytes admit the value");
    assert_eq!(captured.household_time, policy.household_time);
}

#[test]
fn household_time_policy_refuses_missing_unbounded_or_unrelated_commitments() {
    let section = SOURCE
        .find("[household_time]\n")
        .expect("the current policy must capture time coefficients");
    let end = SOURCE[section + 1..]
        .find("\n[")
        .map_or(SOURCE.len(), |offset| section + 1 + offset);
    let mut missing = SOURCE.to_owned();
    missing.replace_range(section..end, "");
    assert!(NationalGamePolicy::parse(&missing).is_err());
    for changed in [
        SOURCE.replace(
            "hours_per_eligible_person = 224",
            "hours_per_eligible_person = 0",
        ),
        SOURCE.replace(
            "hours_per_eligible_person = 224",
            "hours_per_eligible_person = 159",
        ),
        SOURCE.replace(
            "hours_per_eligible_person = 224",
            "hours_per_eligible_person = 673",
        ),
        SOURCE.replace(
            "external_eligible_persons_bps = 8000",
            "external_eligible_persons_bps = 10001",
        ),
        SOURCE.replace(
            "unmet_hours_per_unit = { food = 20 }",
            "unmet_hours_per_unit = { food = 0 }",
        ),
        SOURCE.replace(
            "unmet_hours_per_unit = { food = 20 }",
            "unmet_hours_per_unit = { equipment = 20 }",
        ),
    ] {
        assert_ne!(
            changed, SOURCE,
            "the boundary mutation must change the input"
        );
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

#[test]
fn national_policy_covers_physical_functions_and_distinct_household_needs() {
    let policy = NationalGamePolicy::parse(SOURCE)
        .expect("the authored literal parses as the declared type");
    assert_eq!(policy.commodities.len(), 10);
    assert_eq!(policy.recipes.len(), 9);
    assert_eq!(policy.household_needs.len(), 6);
    let food = &policy.commodities["food"];
    assert_eq!(
        food.kind,
        CommodityKind::Storable {
            grams_per_unit: 14_000
        }
    );
    let housing = &policy.commodities["housing"];
    assert_eq!(
        housing.kind,
        CommodityKind::PeriodService {
            stage: ServiceStage::LocalServiceProvision
        }
    );
    assert_eq!(
        policy
            .household_needs
            .iter()
            .find(|n| n.key == "food")
            .expect("the fixture holds the searched element")
            .basis,
        HouseholdNeedBasis::Persons
    );
    assert_eq!(
        policy
            .household_needs
            .iter()
            .find(|n| n.key == "housing")
            .expect("the fixture holds the searched element")
            .basis,
        HouseholdNeedBasis::Households
    );
    // Renewable food buys replenished inputs; extraction debits a finite reserve.
    assert!(!policy.recipes[&EconomicFunction::Food]
        .inputs
        .contains_key("resource_deposit"));
    assert_eq!(
        policy.recipes[&EconomicFunction::Extraction].inputs["resource_deposit"],
        8
    );
    assert_eq!(policy.commodities["resource_deposit"].price, None);
}

#[test]
fn counterparts_have_finite_separate_resident_and_workforce_counts() {
    let policy = NationalGamePolicy::parse(SOURCE)
        .expect("the authored literal parses as the declared type");
    assert_eq!(policy.counterparts.len(), 12);
    for counterpart in ForeignCounterpart::ALL {
        let profile = &policy.counterparts[&counterpart];
        let counts = profile
            .opening_counts(1_000)
            .expect("the fixture call `opening_counts` succeeds for the authored inputs");
        assert_eq!((counts.persons, counts.households), (1_000, 334));
        assert_eq!(
            (counts.employed, counts.reserve, counts.inactive),
            (405, 45, 550)
        );
        assert_eq!(
            counts.employed + counts.reserve + counts.inactive,
            counts.persons
        );
        assert_eq!(
            profile
                .function_weights_bps
                .iter()
                .map(|v| u64::from(*v))
                .sum::<u64>(),
            10_000
        );
    }
    assert!(policy.counterparts[&ForeignCounterpart::Canada]
        .opening_counts(u64::MAX)
        .is_err());
    let mut invalid = policy.counterparts[&ForeignCounterpart::Canada].clone();
    invalid.persons_per_household = 0;
    assert!(invalid.opening_counts(1_000).is_err());
    invalid.persons_per_household = 3;
    invalid.participation_bps = 10_001;
    assert!(invalid.opening_counts(1_000).is_err());

    let price = policy.commodities["food"]
        .price
        .as_ref()
        .expect("the fixture set the optional field before this read");
    let scaled = price
        .scaled(4_000)
        .expect("the fixture call `scaled` succeeds for the authored inputs");
    assert_eq!(scaled.opening.micro_units(), 112_000_000);
    assert_eq!(scaled.minimum.micro_units(), 28_000_000);
    assert!(price.scaled(0).is_err());
}

#[test]
fn policy_refuses_unknown_sources_invalid_prices_and_same_stage_inputs() {
    for changed in [
        SOURCE.replace("evidence_class = \"Designed\"", "evidence_class = \"Observed\""),
        SOURCE.replace("opening_price_micros = 280000000", "opening_price_micros = 0"),
        SOURCE.replace("basis = \"households\"", "basis = \"jobs\""),
        SOURCE.replace("[counterpart.\"canada\"]", "[counterpart.\"Canada\"]"),
        SOURCE.replace("[process.business_services]\noutput = \"business_services\"\noutput_units_per_batch = 16\nlabor_hours_per_batch = 160\ninputs = { materials = 1, utility = 1 }", "[process.business_services]\noutput = \"business_services\"\noutput_units_per_batch = 16\nlabor_hours_per_batch = 160\ninputs = { housing = 1, utility = 1 }"),
    ] {
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
    assert_eq!(
        NationalGamePolicy::parse("{}"),
        Err(NationalGamePolicyError::Syntax)
    );
}

#[test]
fn source_workplace_identity_keeps_ownership_and_function_independent() {
    let location: EconomicLocation = "county:26163"
        .parse()
        .expect("the authored literal parses as the declared type");
    let private = national_economy::source_workplace_target(
        location,
        EconomicFunction::Food,
        QcewOwnership::Private,
        7,
    )
    .expect("the fixture call `source_workplace_target` succeeds for the authored inputs");
    let public = national_economy::source_workplace_target(
        location,
        EconomicFunction::Food,
        QcewOwnership::LocalGovernment,
        7,
    )
    .expect("the fixture call `source_workplace_target` succeeds for the authored inputs");
    let other = national_economy::source_workplace_target(
        location,
        EconomicFunction::Manufacturing,
        QcewOwnership::Private,
        7,
    )
    .expect("the fixture call `source_workplace_target` succeeds for the authored inputs");
    assert_ne!(private.site_id, public.site_id);
    assert_ne!(private.site_id, other.site_id);
    assert!(private.workplace.canonical_bytes().is_ok());
    assert!(public.workplace.canonical_bytes().is_ok());
    assert!(other.workplace.canonical_bytes().is_ok());
    assert_eq!(private.allocation_weight, 7);
    assert_eq!(private.location, location);
    assert_eq!(
        private,
        national_economy::source_workplace_target(
            location,
            EconomicFunction::Food,
            QcewOwnership::Private,
            7
        )
        .expect("the fixture call `source_workplace_target` succeeds for the authored inputs")
    );
    assert_eq!(
        private.workplace,
        babylon_graph::stable_element::StableElementKey::Node {
            scenario: babylon_persistence::national_economy::NATIONAL_SCENARIO_ID.to_owned(),
            local_name: "site-26163-food-5".to_owned(),
        }
    );
}

#[test]
fn authored_funding_and_equipment_controls_refuse_unaccounted_requirements() {
    let disabled = SOURCE
        .replace("wage_tax_bps = 1500", "wage_tax_bps = 0")
        .replace(
            "private_distribution_bps = 5000",
            "private_distribution_bps = 0",
        );
    let parsed = NationalGamePolicy::parse(&disabled)
        .expect("the authored literal parses as the declared type");
    assert_eq!(parsed.financial.wage_tax_bps, 0);
    assert_eq!(parsed.financial.private_distribution_bps, 0);
    assert!(NationalGamePolicy::parse(&SOURCE.replace(
        "operating_income_tax_bps = 1500",
        "operating_income_tax_bps = 10001"
    ))
    .is_err());
    assert!(NationalGamePolicy::parse(&SOURCE.replace(
        "installation_inputs = { materials = 4 }",
        "installation_inputs = { utility = 4 }"
    ))
    .is_err());
    assert!(NationalGamePolicy::parse(&SOURCE.replace(
        "service_batches_per_unit = 4000",
        "service_batches_per_unit = 0"
    ))
    .is_err());
}

#[test]
fn a_schema_7_recipe_for_a_new_trade_is_refused() {
    let changed = SOURCE.replace("[process.capital_goods]", "[process.consumer_goods]");
    assert_ne!(changed, SOURCE);
    assert_eq!(
        NationalGamePolicy::parse(&changed),
        Err(NationalGamePolicyError::Recipe("consumer_goods".to_owned()))
    );
}

#[test]
fn cargo_eligibility_is_captured_and_cannot_be_inferred_from_mass() {
    use babylon_persistence::national_transport::CargoClass;
    let policy = NationalGamePolicy::parse(SOURCE)
        .expect("the authored literal parses as the declared type");
    assert_eq!(policy.commodities["food"].cargo, Some(CargoClass::General));
    assert_eq!(
        policy.commodities["resources"].cargo,
        Some(CargoClass::DryBulk)
    );
    assert_eq!(policy.commodities["housing"].cargo, None);
    assert_eq!(policy.commodities["resource_deposit"].cargo, None);
    for changed in [
        SOURCE.replacen("cargo_class = \"general\"\n", "", 1),
        SOURCE.replacen(
            "cargo_class = \"general\"",
            "cargo_class = \"unlimited\"",
            1,
        ),
        SOURCE.replace(
            "foreign_procurement_bps = 2500",
            "foreign_procurement_bps = 10001",
        ),
        SOURCE.replace(
            "journey_timing = \"slowest_profile\"",
            "journey_timing = \"instant\"",
        ),
    ] {
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

#[test]
fn owner_exposure_fraction_is_required_bounded_and_separate_from_income() {
    assert_eq!(
        NationalGamePolicy::parse(SOURCE)
            .expect("the authored literal parses as the declared type")
            .households
            .private_owner_households_bps,
        1_000
    );
    for bad in ["0", "10001", "-1"] {
        assert!(NationalGamePolicy::parse(&SOURCE.replace(
            "private_owner_households_bps = 1000",
            &format!("private_owner_households_bps = {bad}")
        ))
        .is_err());
    }
    assert!(
        NationalGamePolicy::parse(&SOURCE.replace("private_owner_households_bps = 1000", ""))
            .is_err()
    );
}

#[test]
fn venue_log_reader_is_required_and_closed() {
    let controlled = SOURCE.to_owned();
    let committee = SOURCE.replace(
        "venue_log_reader = \"controlled_organizer\"",
        "venue_log_reader = \"workplace_committee\"",
    );
    let unknown = SOURCE.replace(
        "venue_log_reader = \"controlled_organizer\"",
        "venue_log_reader = \"unknown_actor\"",
    );
    let missing = SOURCE.replace("venue_log_reader = \"controlled_organizer\"", "");
    assert!(NationalGamePolicy::parse(&controlled).is_ok());
    assert!(NationalGamePolicy::parse(&committee).is_ok());
    assert!(NationalGamePolicy::parse(&unknown).is_err());
    assert!(NationalGamePolicy::parse(&missing).is_err());
}

#[test]
fn city_pd_terms_are_designed_sourced_and_required_from_schema_7() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped national policy");
    let terms = policy.city_pd.as_ref().expect("schema 7 carries [city_pd]");
    assert_eq!(terms.positions, 3_529);
    assert_eq!(terms.visits_per_period, 1);
    assert_eq!(terms.visit_hours, 1);
    assert!(terms.positions_source.starts_with("City of Detroit"));
    // The detention act's two Designed numbers, approved by the Director's card of 2026-12-10.
    let detention = terms.detention.expect("the shipped policy authors the act");
    assert_eq!(
        (detention.force_hours, detention.support_periods),
        (
            babylon_practice_contract::RECOMMENDED_DETENTION_HOURS,
            babylon_practice_contract::RECOMMENDED_SUPPORT_PERIODS
        )
    );
    // A policy that authors neither parses and plays no detention; one alone is refused. City
    // PD's terms come first; the forces above it (ADR347) author their own.
    let neither = SOURCE.replacen("detention_hours = 8\n", "", 1).replacen(
        "detention_support_periods = 1\n",
        "",
        1,
    );
    assert_ne!(neither, SOURCE);
    assert_eq!(
        NationalGamePolicy::parse(&neither)
            .expect("a policy with no detention terms")
            .city_pd
            .expect("its City PD")
            .detention,
        None
    );
    // The wage is still the shipped wage; only its three jobs are separate.
    assert_eq!(
        policy.wages.single().map(Currency::micro_units),
        Some(24_000_000)
    );

    let table = SOURCE
        .find("\n[city_pd]\n")
        .expect("the shipped policy names the City PD's books");
    let without = &SOURCE[..table];
    assert!(NationalGamePolicy::parse(without).is_err());
    // An earlier schema has no such table and refuses one.
    assert!(NationalGamePolicy::parse(&SOURCE.replacen(
        "schema_version = 7",
        "schema_version = 6",
        1
    ))
    .is_err());
    for changed in [
        SOURCE.replace("positions = 3529", "positions = 0"),
        SOURCE.replace("visits_per_period = 1", "visits_per_period = 0"),
        SOURCE.replace("visit_hours = 1\n", "visit_hours = 0\n"),
        SOURCE.replace("detention_hours = 8\n", "detention_hours = 0\n"),
        SOURCE.replace("detention_hours = 8\n", ""),
        SOURCE.replace("detention_support_periods = 1\n", ""),
        SOURCE.replace(
            "detention_support_periods = 1\n",
            "detention_support_periods = 0\n",
        ),
        SOURCE.replace(
            "[city_pd]\nevidence_class = \"Designed\"",
            "[city_pd]\nevidence_class = \"Observed\"",
        ),
        SOURCE.replace(
            "positions_source = \"City of Detroit",
            "positions_source = \"\"\n# City of Detroit",
        ),
    ] {
        assert_ne!(changed, SOURCE, "the mutation must change the input");
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

#[test]
fn county_review_terms_are_designed_and_required_from_schema_7() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped national policy");
    let terms = policy
        .county_review
        .as_ref()
        .expect("schema 7 carries [county_review]");
    assert_eq!(terms.county.as_str(), "26163");
    assert_eq!(terms.first_session_period, 4);
    assert_eq!(terms.session_hours, 2);
    assert_eq!(terms.bring_hours, 2);
    // The two bodies are the hearing's claimants and the organizer's local partner.
    let hearing = policy
        .organizer
        .hearing
        .as_ref()
        .expect("the shipped policy holds the relief hearing");
    assert_eq!(terms.claimants_body_label, hearing.claimant_label);
    assert_eq!(terms.aid_body_label, policy.organizer.local_partner_label);

    let table = SOURCE
        .find("\n[county_review]\n")
        .expect("the shipped policy names the county review's terms");
    assert!(NationalGamePolicy::parse(&SOURCE[..table]).is_err());
    // An earlier schema has no such table and refuses one.
    assert!(NationalGamePolicy::parse(&SOURCE.replacen(
        "schema_version = 7",
        "schema_version = 6",
        1
    ))
    .is_err());
    for changed in [
        SOURCE.replace(
            "[county_review]\nevidence_class = \"Designed\"",
            "[county_review]\nevidence_class = \"Observed\"",
        ),
        SOURCE.replace("first_session_period = 4", "first_session_period = 0"),
        SOURCE.replace("session_hours = 2", "session_hours = 0"),
        SOURCE.replace("bring_hours = 2", "bring_hours = 0"),
        SOURCE.replace(
            "claimants_body_label = \"Wayne Relief Claimants Assembly\"",
            "claimants_body_label = \"Another assembly\"",
        ),
        SOURCE.replace(
            "aid_body_label = \"Wayne Local Aid Partners\"",
            "aid_body_label = \"Another partner\"",
        ),
        SOURCE.replace(
            "[county_review]\nevidence_class = \"Designed\"\ncounty = \"26163\"",
            "[county_review]\nevidence_class = \"Designed\"\ncounty = \"26125\"",
        ),
    ] {
        assert_ne!(changed, SOURCE, "the mutation must change the input");
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

const TWELVE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../content/scenarios/national-rebuilt/defines.toml"
));

/// The text with `old` replaced by `new`; `old` must be in it exactly once.
fn replace_once(text: &str, old: &str, new: &str) -> String {
    assert_eq!(text.matches(old).count(), 1, "{old}");
    text.replacen(old, new, 1)
}

/// The text without the block that opens at `start` (through its blank line).
fn remove_block(text: &str, start: &str) -> String {
    let from = text.find(start).expect("a block to remove");
    let to = from + text[from..].find("\n\n").expect("its blank line") + 2;
    let mut out = text.to_owned();
    out.replace_range(from..to, "");
    out
}

/// The text without any `[[household_wants]]` row, and without the handling rows that only a want
/// gives consumer goods and cars: a scenario with the needs alone.
fn without_wants(text: &str) -> String {
    let mut out = text.to_owned();
    while out.contains("[[household_wants]]\n") {
        out = remove_block(&out, "[[household_wants]]\n");
    }
    for good in ["consumer_goods", "cars"] {
        out = without_handling(&out, good);
    }
    out
}

/// The text without the two handling lines of one good.
fn without_handling(text: &str, good: &str) -> String {
    let start = text
        .find(&format!("[commodity.{good}]\n"))
        .expect("the good's block");
    let end = start + text[start..].find("\n\n").expect("the block ends");
    let kept: Vec<&str> = text[start..end]
        .lines()
        .filter(|line| !line.starts_with("handling_"))
        .collect();
    assert_eq!(kept.len() + 2, text[start..end].lines().count(), "{good}");
    format!("{}{}{}", &text[..start], kept.join("\n"), &text[end..])
}

/// The text without any `[[place_grants]]` row.
fn without_grants(text: &str) -> String {
    let mut out = text.to_owned();
    while out.contains("[[place_grants]]\n") {
        out = remove_block(&out, "[[place_grants]]\n");
    }
    out
}

/// The text without its luxury scales, which are its last table.
fn without_luxury_scales(text: &str) -> String {
    let at = text.find("[luxury_scale.by_account]").expect("the scales");
    assert!(
        text[at..]
            .lines()
            .skip(1)
            .all(|line| line.is_empty() || line.starts_with('"')),
        "the scales are the last table"
    );
    text[..at].to_owned()
}

#[test]
fn the_rebuilt_scenario_parses() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the rebuilt scenario parses");
    assert_eq!(policy.trades, TradeSet::Twelve);
    assert_eq!(policy.commodities.len(), 19);
    assert_eq!(policy.recipes.len(), 18);
    assert_eq!(policy.household_needs.len(), 6);
    assert_eq!(policy.wages, GameWages::Observed);
    assert_eq!(policy.wages.single(), None);
    assert_eq!(policy.households.next_forty_households_bps, Some(4000));
    let order = policy.markets.paying_order.as_ref().expect("paying order");
    assert_eq!(
        order.as_slice(),
        [
            "food",
            "materials",
            "consumer_goods",
            "cars",
            "utility",
            "housing",
            "business_services",
            "household_services",
            "leisure",
            "resources",
            "copper",
            "chips",
            "iron_ore",
            "steel",
            "lithium",
            "cobalt"
        ]
    );
    let canada = &policy.counterparts[&ForeignCounterpart::Canada];
    assert_eq!(
        canada.wage,
        GameProfileWage::FractionOfUnitedStates { bps: 8333 }
    );
    assert_eq!(canada.function_weights_bps.len(), 19);
    assert_eq!(
        canada
            .function_weights_bps
            .iter()
            .map(|w| u64::from(*w))
            .sum::<u64>(),
        10_000
    );
    assert!(policy
        .recipes
        .contains_key(&EconomicFunction::ConsumerGoods));
    assert!(policy
        .recipes
        .contains_key(&EconomicFunction::LeisureHospitality));
}

#[test]
fn a_price_scale_is_refused_under_schema_8() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the rebuilt scenario");
    assert!(policy
        .counterparts
        .values()
        .all(|p| p.price_scale_bps == 10_000));
    // Mexico's own block, through its scale line.
    let start = TWELVE.find("[counterpart.\"mexico\"]").expect("mexico");
    let end = start
        + TWELVE[start..]
            .find("price_scale_bps = 10000")
            .expect("its scale");
    let changed = format!(
        "{}price_scale_bps = 4000{}",
        &TWELVE[..end],
        &TWELVE[end + "price_scale_bps = 10000".len()..]
    );
    assert_eq!(
        NationalGamePolicy::parse(&changed).err(),
        Some(NationalGamePolicyError::Profile("mexico".to_owned()))
    );
    // The shipped file's scales (schema 7) still parse.
    assert!(NationalGamePolicy::parse(SOURCE).is_ok());
}

#[test]
fn the_shipped_policy_keeps_its_shape() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped policy");
    assert_eq!(policy.trades, TradeSet::Ten);
    assert_eq!(
        policy.wages,
        GameWages::Single(Currency::from_micro_units(24_000_000))
    );
    assert_eq!(policy.markets.paying_order, None);
    assert_eq!(policy.households.next_forty_households_bps, None);
    assert_eq!(policy.commodities.len(), 10);
    assert_eq!(policy.recipes.len(), 9);
    let canada = &policy.counterparts[&ForeignCounterpart::Canada];
    assert_eq!(
        canada.wage,
        GameProfileWage::PerHour(Currency::from_micro_units(20_000_000))
    );
    assert_eq!(canada.function_weights_bps.len(), 10);
}

#[test]
fn schema_8_keys_are_refused_under_schema_7() {
    let bands = SOURCE.replace(
        "private_owner_households_bps = 1000\n",
        "private_owner_households_bps = 1000\nnext_forty_households_bps = 4000\n",
    );
    let order = SOURCE.replace(
        "journey_timing =",
        "paying_order = [\"food\"]\njourney_timing =",
    );
    for changed in [bands, order] {
        assert_ne!(changed, SOURCE);
        assert_eq!(
            NationalGamePolicy::parse(&changed),
            Err(NationalGamePolicyError::Shape)
        );
    }
}

fn shape_or_profile(changed: &str) {
    assert_ne!(changed, TWELVE);
    assert!(
        matches!(
            NationalGamePolicy::parse(changed),
            Err(NationalGamePolicyError::Shape | NationalGamePolicyError::Profile(_))
        ),
        "{:?}",
        NationalGamePolicy::parse(changed)
    );
}

#[test]
fn schema_8_needs_all_its_keys() {
    // Without its order the scenario is refused for the order; its wants name the order's products
    // and would be refused first, so the wants are taken out of this case.
    let mut no_order = without_wants(TWELVE);
    let order_start = no_order.find("\npaying_order = ").expect("order") + 1;
    let order_end = order_start + no_order[order_start..].find('\n').expect("eol") + 1;
    no_order.replace_range(order_start..order_end, "");
    shape_or_profile(&no_order);
    shape_or_profile(&TWELVE.replace("next_forty_households_bps = 4000\n", ""));
    shape_or_profile(&TWELVE.replace(
        "work_hours_per_person = 160\n",
        "work_hours_per_person = 160\ndefault_wage_micros_per_hour = 24000000\n",
    ));
    shape_or_profile(&TWELVE.replace(
        "function_weights_bps = [1546, 299, 120, 19, 1, 657, 135, 12, 1937, 71, 53, 237, 3782, 1, 10, 1, 409, 685, 25]",
        "function_weights_bps = [1200, 300, 1000, 1200, 800, 1800, 800, 2000, 600, 300]",
    ));
    // A schema 7 wage key under schema 8 is a shape fault, not a profile fault.
    assert!(matches!(
        NationalGamePolicy::parse(&TWELVE.replace(
            "wage_fraction_bps = 8333",
            "wage_micros_per_hour = 20000000",
        )),
        Err(NationalGamePolicyError::Shape)
    ));
    shape_or_profile(&TWELVE.replace("wage_fraction_bps = 8333", "wage_fraction_bps = 10001"));
    shape_or_profile(&TWELVE.replace("wage_fraction_bps = 8333", "wage_fraction_bps = 0"));
    let mut eleven = TWELVE.to_owned();
    let at = eleven.find("[process.consumer_goods]").expect("process");
    let end = at + eleven[at..].find("\n\n").expect("blank") + 2;
    eleven.replace_range(at..end, "");
    shape_or_profile(&eleven);
}

#[test]
fn an_order_of_paying_is_refused_when_wrong() {
    let original = "paying_order = [\"food\", \"materials\", \"consumer_goods\", \"cars\", \"utility\", \"housing\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\"]";
    assert!(TWELVE.contains(original));
    let with = |order: &str| TWELVE.replace(original, &format!("paying_order = [{order}]"));
    let cases = [
        // an unknown product
        with("\"food\", \"materials\", \"consumer_goods\", \"cars\", \"utility\", \"housing\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\", \"nothing\""),
        // a product twice
        with("\"food\", \"materials\", \"consumer_goods\", \"cars\", \"utility\", \"housing\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\", \"food\""),
        // a storable household need after a service
        with("\"food\", \"utility\", \"housing\", \"materials\", \"consumer_goods\", \"cars\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\""),
        // a storable household need left out (the wants name materials and are refused first, so
        // this case runs on the text without them)
        without_wants(TWELVE).replace(original, "paying_order = [\"food\", \"consumer_goods\", \"cars\", \"utility\", \"housing\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\"]"),
        // utility after a local service (household services is one; housing and business services
        // are of the utility stage)
        with("\"food\", \"materials\", \"consumer_goods\", \"cars\", \"housing\", \"business_services\", \"household_services\", \"utility\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\""),
        // a product with no price
        with("\"food\", \"materials\", \"consumer_goods\", \"cars\", \"utility\", \"housing\", \"business_services\", \"household_services\", \"leisure\", \"resources\", \"copper\", \"chips\", \"iron_ore\", \"steel\", \"lithium\", \"cobalt\", \"resource_deposit\""),
    ];
    for (index, changed) in cases.into_iter().enumerate() {
        assert_ne!(changed, TWELVE);
        assert!(
            matches!(
                NationalGamePolicy::parse(&changed),
                Err(NationalGamePolicyError::Profile(ref what)) if what == "paying order"
            ),
            "case {index}: {:?}",
            NationalGamePolicy::parse(&changed)
        );
    }
}

#[test]
fn bands_need_a_bottom_half() {
    let changed = TWELVE.replace(
        "private_owner_households_bps = 1000\n# The next 40% by earnings, the better-paid earning account (rule O17).\nnext_forty_households_bps = 4000",
        "private_owner_households_bps = 1000\nnext_forty_households_bps = 9000",
    );
    assert_ne!(changed, TWELVE);
    assert!(matches!(
        NationalGamePolicy::parse(&changed),
        Err(NationalGamePolicyError::Profile(_))
    ));
}

#[test]
fn schema_8_weights_split_consumer_goods_from_capital_and_leisure_from_services() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the rebuilt scenario parses");
    let shipped = NationalGamePolicy::parse(SOURCE).expect("the shipped policy parses");
    // The fixture's weights were the shipped ten split by a rule. The rebuilt scenario's weights are
    // the builder's own (Task 12), so the rule no longer holds; what stays is the shape: the same
    // counterparts, a weight for each trade (consumer goods at place 3, leisure at place 9, apart from
    // capital and household services), summing to 10,000.
    assert_eq!(policy.counterparts.len(), shipped.counterparts.len());
    for (counterpart, profile) in &policy.counterparts {
        assert!(shipped.counterparts.contains_key(counterpart));
        assert_eq!(profile.function_weights_bps.len(), 19, "{counterpart:?}");
        let weights = profile.function_weights_bps.iter();
        let sum: u64 = weights.map(|weight| u64::from(*weight)).sum();
        assert_eq!(sum, 10_000, "{counterpart:?}");
    }
    // Every counterpart's weights, as the text has them.
    let pinned: [(ForeignCounterpart, [u16; 19]); 12] = [
        (
            ForeignCounterpart::Canada,
            [
                1546, 299, 120, 19, 1, 657, 135, 12, 1937, 71, 53, 237, 3782, 1, 10, 1, 409, 685,
                25,
            ],
        ),
        (
            ForeignCounterpart::Mexico,
            [
                1619, 266, 117, 21, 1, 654, 162, 8, 1937, 70, 50, 232, 3757, 1, 9, 1, 391, 685, 19,
            ],
        ),
        (
            ForeignCounterpart::China,
            [
                1650, 242, 83, 19, 1, 652, 143, 6, 1937, 69, 49, 230, 3835, 1, 9, 1, 373, 685, 15,
            ],
        ),
        (
            ForeignCounterpart::Russia,
            [
                1639, 260, 81, 19, 1, 653, 137, 6, 1937, 70, 51, 234, 3812, 1, 9, 1, 388, 685, 16,
            ],
        ),
        (
            ForeignCounterpart::India,
            [
                1652, 242, 83, 19, 1, 652, 138, 6, 1937, 69, 49, 230, 3838, 1, 9, 1, 373, 685, 15,
            ],
        ),
        (
            ForeignCounterpart::Japan,
            [
                1611, 268, 96, 20, 1, 654, 136, 7, 1937, 70, 51, 227, 3829, 1, 9, 1, 380, 685, 17,
            ],
        ),
        (
            ForeignCounterpart::EuropeanUnion,
            [
                1638, 247, 87, 19, 1, 652, 142, 6, 1937, 70, 50, 229, 3836, 1, 9, 1, 374, 685, 16,
            ],
        ),
        (
            ForeignCounterpart::RemainingEurope,
            [
                1634, 259, 84, 19, 1, 653, 142, 6, 1937, 70, 51, 233, 3814, 1, 9, 1, 385, 685, 16,
            ],
        ),
        (
            ForeignCounterpart::LatinAmericaCaribbean,
            [
                1650, 246, 82, 19, 1, 652, 139, 7, 1937, 69, 50, 230, 3830, 1, 9, 1, 376, 685, 16,
            ],
        ),
        (
            ForeignCounterpart::WestAsiaNorthAfrica,
            [
                1650, 244, 83, 19, 1, 652, 137, 6, 1937, 70, 50, 230, 3834, 1, 9, 1, 375, 685, 16,
            ],
        ),
        (
            ForeignCounterpart::SubSaharanAfrica,
            [
                1652, 242, 83, 19, 1, 652, 137, 6, 1937, 69, 50, 230, 3837, 1, 9, 1, 374, 685, 15,
            ],
        ),
        (
            ForeignCounterpart::RemainingAsiaPacific,
            [
                1649, 243, 84, 20, 1, 652, 142, 6, 1937, 69, 49, 230, 3833, 1, 9, 1, 373, 685, 16,
            ],
        ),
    ];
    for (counterpart, weights) in pinned {
        assert_eq!(
            policy.counterparts[&counterpart].function_weights_bps, weights,
            "{counterpart:?}"
        );
    }
    assert_eq!(
        policy.dependency.function_weights_bps,
        [1653, 240, 83, 19, 1, 652, 137, 6, 1937, 70, 49, 229, 3841, 1, 9, 1, 372, 685, 15,]
    );
}

#[test]
fn consumer_goods_must_be_a_storable_good_and_leisure_a_period_service() {
    let goods = "[commodity.consumer_goods]\ncargo_class = \"general\"\ngrams_per_unit = 4\nhandling_hours = 1\nhandling_units = 104\nkind = \"storable\"\n";
    let as_service = replace_once(
        TWELVE,
        goods,
        "[commodity.consumer_goods]\ngrams_per_unit = 0\nkind = \"service\"\n",
    );
    assert!(matches!(
        NationalGamePolicy::parse(&as_service),
        Err(NationalGamePolicyError::Profile(_))
    ));
    let leisure = "[commodity.leisure]\ngrams_per_unit = 0\nkind = \"service\"\n";
    let as_good = replace_once(
        TWELVE,
        leisure,
        "[commodity.leisure]\ncargo_class = \"general\"\ngrams_per_unit = 40\nhandling_hours = 5\nhandling_units = 52\nkind = \"storable\"\n",
    );
    assert!(matches!(
        NationalGamePolicy::parse(&as_good),
        Err(NationalGamePolicyError::Profile(_))
    ));
}

// ---- Task 1 of stage 5: the keys of the rebuilt opening (schema 8) ----

fn expect_error(changed: &str, expected: NationalGamePolicyError) {
    assert_ne!(changed, TWELVE, "the mutation must change the input");
    assert_eq!(NationalGamePolicy::parse(changed), Err(expected));
}

#[test]
fn the_rebuilt_scenario_takes_the_fund_and_the_programs() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the schema 8 scenario");
    assert_eq!(policy.household_wants.len(), 17);
    let fund = policy.fund.as_ref().expect("a fund");
    assert_eq!(fund.wage_tax_share_bps, 2_654);
    assert_eq!(fund.operating_income_tax_share_bps, 2_654);
    assert_eq!(fund.reserve_periods, 2);
    assert_eq!(fund.share_by_part.len(), 187);
    assert_eq!(fund.share_by_part["01073"], 4_138);
    let keys: Vec<_> = policy.programs.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["laid_off", "no_earner", "residence"]);
    assert!(policy.programs.iter().all(|p| p.rank == 0));
    assert_eq!(
        policy.programs[0].terms,
        GameProgramTerms::AfterLayoff {
            wage_share_bps: 5_000,
            half_periods: 13
        }
    );
    assert_eq!(
        policy.programs[0].recipients,
        GameProgramRecipients::EarningOrResidenceAtOpening
    );
    assert_eq!(
        policy.programs[1].terms,
        GameProgramTerms::OwnNeeds { share_bps: 10_000 }
    );
    assert_eq!(
        policy.programs[1].recipients,
        GameProgramRecipients::NoEarnerAtOpening
    );
    assert_eq!(
        policy.programs[2].terms,
        GameProgramTerms::OwnNeeds { share_bps: 10_000 }
    );
    assert_eq!(
        policy.programs[2].recipients,
        GameProgramRecipients::CollectiveResidenceAtOpening
    );
    assert_eq!(policy.luxury_scales.len(), 70);
    assert_eq!(policy.place_grants.len(), 73);
    assert_eq!(policy.crossing_services, ["business_services"]);
    assert_eq!(
        policy.country_services,
        ["business_services", "leisure", "utility"]
    );
}

#[test]
fn the_rebuilt_scenario_takes_the_places_and_the_markets() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the schema 8 fixture");
    assert_eq!(
        policy.place_services,
        ["household_services", "housing", "public_provision"]
    );
    assert_eq!(
        policy.map_basis,
        Some(GameMapBasis {
            food_labor_hours_per_batch: 16,
            food_output_units_per_batch: 16,
            food_units_per_person: 1,
            food_grams_per_unit: 14_000,
        })
    );
    let GameProcurement::ByProduct { import_bps, .. } = &policy.markets.procurement else {
        panic!("schema 8 procurement is by product");
    };
    // Each product that crosses a border: the goods and the crossing service. The shares follow the builder's numbers.
    assert_eq!(
        import_bps
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>(),
        [
            ("business_services", 357),
            ("cars", 4_305),
            ("chips", 4_392),
            ("cobalt", 7_428),
            ("consumer_goods", 5_000),
            ("copper", 4_500),
            ("equipment", 3_124),
            ("food", 1_193),
            ("iron_ore", 842),
            ("lithium", 5_213),
            ("materials", 2_556),
            ("resources", 2_746),
            ("steel", 2_061),
        ]
    );
    let canada = &policy.counterparts[&ForeignCounterpart::Canada];
    let export = canada.export_bps.as_ref().expect("export shares");
    assert_eq!(
        export
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>(),
        [
            ("business_services", 1_492),
            ("cars", 1_281),
            ("chips", 1_948),
            ("cobalt", 0),
            ("consumer_goods", 339),
            ("copper", 0),
            ("equipment", 0),
            ("food", 697),
            ("iron_ore", 1_475),
            ("lithium", 0),
            ("materials", 1_125),
            ("resources", 1_507),
            ("steel", 561),
        ]
    );
    assert!(policy
        .dependency
        .export_bps
        .as_ref()
        .is_some_and(|rows| rows.len() == 13 && rows.values().all(|bps| *bps == 0)));
}

/// ADR475: each region's people by age, births and deaths are its own, from the World Bank's figures;
/// `tools/make_world_lives.py` holds the numbers to them.
#[test]
fn every_region_abroad_has_its_own_ages_births_and_deaths() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the schema 8 fixture");
    let lives = |region: ForeignCounterpart| {
        policy
            .lives(EconomicLocation::Foreign(region))
            .expect("a region's own lives")
    };
    let africa = lives(ForeignCounterpart::SubSaharanAfrica);
    let japan = lives(ForeignCounterpart::Japan);
    assert_eq!(africa.ages_bps, [4_314, 539, 4_827, 320]);
    assert_eq!(
        africa.rates.births_per_million_working_age_per_period,
        5_229
    );
    assert_eq!(japan.ages_bps, [1_173, 147, 5_680, 3_000]);
    assert_eq!(japan.rates.births_per_million_working_age_per_period, 772);
    for profile in policy.counterparts.values().chain([&policy.dependency]) {
        let lives = profile.lives.expect("every region has a row");
        assert_eq!(
            lives.ages_bps.into_iter().map(u32::from).sum::<u32>(),
            10_000
        );
    }
    assert_eq!(policy.household_time.external_eligible_persons_bps, None);

    let row = TWELVE
        .lines()
        .find(|line| line.starts_with("lives = "))
        .expect("a region's lives");
    let without = TWELVE.replacen(&format!("{row}\n"), "", 1);
    assert_eq!(
        NationalGamePolicy::parse(&without).expect_err("a region without its lives"),
        NationalGamePolicyError::Shape
    );
    let short = TWELVE.replacen("ages_bps = [1600, ", "ages_bps = [1599, ", 1);
    assert_ne!(short, TWELVE);
    assert!(matches!(
        NationalGamePolicy::parse(&short).expect_err("ages that miss a person"),
        NationalGamePolicyError::Profile(_)
    ));
    let one_mix = TWELVE.replacen(
        "[household_time]\n",
        "[household_time]\nexternal_eligible_persons_bps = 8000\n",
        1,
    );
    assert_eq!(
        NationalGamePolicy::parse(&one_mix).expect_err("one mix for every region"),
        NationalGamePolicyError::Shape
    );
}

#[test]
fn the_rebuilt_scenario_takes_the_machines_and_the_handling() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the schema 8 fixture");
    let GameMachines::Workers {
        workers_per_machine,
        life_periods,
    } = &policy.equipment.machines
    else {
        panic!("schema 8 machines are by workers");
    };
    assert_eq!(workers_per_machine.len(), 18);
    // Each trade's class life (ADR371) at 13 periods a year: food's 12 years, energy's 28.
    assert!(life_periods.keys().eq(workers_per_machine.keys()));
    assert_eq!(life_periods[&EconomicFunction::Food], 156);
    assert_eq!(life_periods[&EconomicFunction::EnergyUtilities], 364);
    assert_eq!(life_periods[&EconomicFunction::ConstructionHousing], 78);
    assert_eq!(workers_per_machine[&EconomicFunction::Food], 4);
    assert_eq!(
        workers_per_machine[&EconomicFunction::HouseholdServices],
        40
    );
    assert_eq!(policy.handling_hours_per_unit, None);
    for (key, commodity) in &policy.commodities {
        // The goods a need or a want names take a handling row; its figures follow the builder.
        let expected = match key.as_str() {
            "food" | "cars" => Some(GameHandling {
                hours: 5,
                units: 52,
            }),
            "consumer_goods" => Some(GameHandling {
                hours: 1,
                units: 104,
            }),
            "materials" => Some(GameHandling {
                hours: 6,
                units: 29,
            }),
            _ => None,
        };
        assert_eq!(commodity.handling, expected, "{key}");
    }
    // Every recipe carries the margin the builder observed, but public provision, which has none.
    let margins = [
        (EconomicFunction::Food, 1_791),
        (EconomicFunction::Extraction, 753),
        (EconomicFunction::EnergyUtilities, 2_733),
        (EconomicFunction::Manufacturing, 1_503),
        (EconomicFunction::CapitalGoods, 1_411),
        (EconomicFunction::ConstructionHousing, 4_556),
        (EconomicFunction::HouseholdServices, 330),
        (EconomicFunction::BusinessServices, 2_422),
        (EconomicFunction::ConsumerGoods, 1_884),
        (EconomicFunction::Copper, 1_281),
        (EconomicFunction::Chips, 1_515),
        (EconomicFunction::IronOre, 723),
        (EconomicFunction::Steel, 997),
        (EconomicFunction::Cars, 1_256),
        (EconomicFunction::Lithium, 976),
        (EconomicFunction::Cobalt, 1_092),
        (EconomicFunction::LeisureHospitality, 473),
    ];
    for (function, margin) in margins {
        assert_eq!(
            policy.recipes[&function].margin_bps,
            Some(margin),
            "{function:?}"
        );
    }
    assert_eq!(policy.recipes.len(), margins.len() + 1);
    assert_eq!(
        policy.recipes[&EconomicFunction::PublicProvisioning].margin_bps,
        None
    );
}

#[test]
fn the_shipped_policy_keeps_its_arms() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped policy");
    assert_eq!(policy.markets.procurement, GameProcurement::Single(2_500));
    assert_eq!(
        policy.equipment.machines,
        GameMachines::Batches {
            batches_per_unit_per_period: 40,
            service_batches_per_unit: 4_000,
            opening_remaining_service_bps: [2_500, 5_000, 7_500, 10_000],
        }
    );
    assert_eq!(policy.handling_hours_per_unit, Some(1));
    assert_eq!(policy.household_wants.len(), 0);
    assert_eq!(policy.fund, None);
    assert_eq!(policy.programs.len(), 0);
    assert_eq!(policy.luxury_scales.len(), 0);
    assert_eq!(policy.place_services.len(), 0);
    assert_eq!(policy.crossing_services.len(), 0);
    assert_eq!(policy.country_services.len(), 0);
    assert_eq!(policy.place_grants.len(), 0);
    assert_eq!(policy.map_basis, None);
    assert!(policy.commodities.values().all(|c| c.handling.is_none()));
    assert!(policy.recipes.values().all(|r| r.margin_bps.is_none()));
    assert!(policy.counterparts.values().all(|c| c.export_bps.is_none()));
}

#[test]
fn builder_keys_are_refused_under_schema_7() {
    let at = |anchor: &str, add: &str| {
        let changed = SOURCE.replacen(anchor, &format!("{anchor}{add}"), 1);
        assert_ne!(changed, SOURCE, "{anchor}");
        changed
    };
    let cases = [
        at("[markets]\n", "import_bps = { food = 1 }\n"),
        at("[markets]\n", "place_services = [\"housing\"]\n"),
        at("[commodity.food]\n", "handling_hours = 1\nhandling_units = 1\n"),
        at("[process.food]\n", "margin_bps = 10\n"),
        at("[equipment]\n", "workers_per_machine = { food = 4 }\n"),
        at("[equipment]\n", "life_periods_per_year = 13\n"),
        at("[counterpart.\"canada\"]\n", "export_bps = { food = 1 }\n"),
        format!("{SOURCE}\n[grain.basis]\nfood_labor_hours_per_batch = 16\nfood_output_units_per_batch = 16\nfood_units_per_person = 1\nfood_grams_per_unit = 14000\n"),
        format!("{SOURCE}\n[fund]\nevidence_class = \"Designed\"\nwage_tax_share_bps = 0\noperating_income_tax_share_bps = 0\nreserve_periods = 2\n"),
        format!("{SOURCE}\n[[programs]]\nkey = \"no_earner\"\nkind = \"per_person\"\nrank = 0\namount_per_person_micros = 1595033714\nrecipients = \"no_earner_at_opening\"\n"),
        at("[commodity.food]\n", "handling_units = 1\n"),
        at("[dependency]\n", "export_bps = { food = 1 }\n"),
        format!("{SOURCE}\n[luxury_scale]\nby_account = {{}}\n"),
        format!("{SOURCE}\n[[household_wants]]\ngood = \"food\"\ntier = \"comfort\"\nbasis = \"persons\"\nunits_per_basis = 1\n"),
    ];
    for changed in cases {
        assert_ne!(changed, SOURCE);
        assert!(
            matches!(
                NationalGamePolicy::parse(&changed),
                Err(NationalGamePolicyError::Shape)
            ),
            "{:?}",
            NationalGamePolicy::parse(&changed)
        );
    }
}

fn remove_between(text: &str, start: &str, end: &str) -> String {
    let from = text.find(start).expect("start");
    let to = from + text[from..].find(end).expect("end") + end.len();
    let mut out = text.to_owned();
    out.replace_range(from..to, "");
    out
}

#[test]
fn schema_8_needs_the_builder_keys() {
    let no_fund = remove_block(TWELVE, "[fund]");
    let no_programs = remove_block(
        &remove_block(
            &remove_block(TWELVE, "[[programs]]\nhalf_periods"),
            "[[programs]]\nkey = \"no_earner\"",
        ),
        "[[programs]]\nkey = \"residence\"",
    );
    let one_program = remove_block(TWELVE, "[[programs]]\nkey = \"no_earner\"");
    let no_basis = remove_block(TWELVE, "[grain.basis]");
    let no_import = remove_between(TWELVE, "import_bps = {", "}\n");
    let no_export = remove_between(TWELVE, "export_bps = {", "}\n");
    let no_workers = remove_between(TWELVE, "workers_per_machine = {", "}\n");
    let no_life = remove_between(
        TWELVE,
        "[equipment.class_lives]\n",
        "public_provisioning = { asset_class = \"00.11\", class_life_years = 10 }\n",
    );
    let old_life = TWELVE.replacen(
        "[equipment]\n",
        "[equipment]\nmachine_life_periods = 100\n",
        1,
    );
    let old_handling = TWELVE.replacen(
        "missing_peer_weight_per_establishment",
        "handling_hours_per_unit = 1\nmissing_peer_weight_per_establishment",
        1,
    );
    let old_procurement = TWELVE.replacen(
        "journey_timing",
        "foreign_procurement_bps = 2500\njourney_timing",
        1,
    );
    let old_machines = TWELVE.replacen(
        "[equipment]\n",
        "[equipment]\nbatches_per_unit_per_period = 40\n",
        1,
    );
    let no_handling = TWELVE.replacen("handling_hours = 5\nhandling_units = 52\n", "", 1);
    let no_margin = TWELVE.replacen("margin_bps = 1791\n", "", 1);
    for changed in [
        no_fund,
        no_programs,
        one_program,
        no_basis,
        no_import,
        no_export,
        no_workers,
        no_life,
        old_handling,
        old_procurement,
        old_machines,
        no_handling,
        no_margin,
    ] {
        expect_error(&changed, NationalGamePolicyError::Shape);
    }
    // The one life of every trade before ADR371 is no key of either schema.
    expect_error(&old_life, NationalGamePolicyError::Syntax);
    let old_seven = SOURCE.replacen(
        "[equipment]\n",
        "[equipment]\nmachine_life_periods = 100\n",
        1,
    );
    assert_ne!(old_seven, SOURCE);
    assert_eq!(
        NationalGamePolicy::parse(&old_seven),
        Err(NationalGamePolicyError::Syntax)
    );
}

fn profile(name: &str) -> NationalGamePolicyError {
    NationalGamePolicyError::Profile(name.to_owned())
}

#[test]
fn bad_builder_values_are_refused() {
    let no_earner = "[[programs]]\nkey = \"no_earner\"\nkind = \"own_needs\"\nrank = 0\nrecipients = \"no_earner_at_opening\"\nshare_bps = 10000\n";
    let no_earner_with =
        |old: &str, new: &str| replace_once(TWELVE, no_earner, &no_earner.replace(old, new));
    let cases: Vec<(String, NationalGamePolicyError)> = vec![
        (TWELVE.replacen("handling_hours = 5", "handling_hours = 0", 1), profile("handling")),
        (TWELVE.replacen("handling_units = 52", "handling_units = 0", 1), profile("handling")),
        (TWELVE.replacen("import_bps = { business_services = 357", "import_bps = { business_services = 10001", 1), profile("import_bps")),
        (TWELVE.replacen("export_bps = { business_services = 1492", "export_bps = { business_services = 10001", 1), profile("export_bps")),
        (TWELVE.replacen("margin_bps = 1791", "margin_bps = 100001", 1), profile("margin_bps")),
        (TWELVE.replacen("food = 4,", "food = 0,", 1), profile("workers_per_machine")),
        (TWELVE.replacen("life_periods_per_year = 13\n", "", 1), profile("life_periods_per_year")),
        (TWELVE.replacen("life_periods_per_year = 13", "life_periods_per_year = 12", 1), profile("life_periods_per_year")),
        (TWELVE.replacen("food = { asset_class = \"20.4\", class_life_years = 12 }", "food = { asset_class = \"20.4\", class_life_years = 0 }", 1), profile("class_lives")),
        (TWELVE.replacen("food = { asset_class = \"20.4\", class_life_years = 12 }", "food = { asset_class = \"20.4\", class_life_years = 51 }", 1), profile("class_lives")),
        (TWELVE.replacen("food = { asset_class = \"20.4\", class_life_years = 12 }", "food = { asset_class = \"food\", class_life_years = 12 }", 1), profile("class_lives")),
        (TWELVE.replacen("food = { asset_class = \"20.4\", class_life_years = 12 }\n", "", 1), profile("class_lives")),
        (TWELVE.replacen("food = { asset_class = \"20.4\", class_life_years = 12 }", "food = { asset_class = \"20.4\", class_life_years = 12 }\ndistribution_transport = { asset_class = \"40.0\", class_life_years = 7 }", 1), profile("class_lives")),
        (TWELVE.replace("wage_tax_share_bps = 2654", "wage_tax_share_bps = 10001"), profile("fund")),
        (TWELVE.replace("reserve_periods = 2", "reserve_periods = 0"), profile("fund")),
        (TWELVE.replace("reserve_periods = 2", "reserve_periods = 17"), profile("fund")),
        (TWELVE.replace("key = \"no_earner\"", "key = \"other\""), profile("program")),
        (TWELVE.replace("key = \"no_earner\"", "key = \"laid_off\""), profile("program")),
        (TWELVE.replace("kind = \"after_layoff\"\nrank = 0", "kind = \"after_layoff\"\nrank = 256"), profile("program")),
        (TWELVE.replace("wage_share_bps = 5000", "wage_share_bps = 0"), profile("program")),
        (TWELVE.replace("wage_share_bps = 5000", "wage_share_bps = 10001"), profile("program")),
        (TWELVE.replace("half_periods = 13", "half_periods = 0"), profile("program")),
        (TWELVE.replace("half_periods = 13", "half_periods = 27"), profile("program")),
        (no_earner_with("share_bps = 10000", "share_bps = 0"), profile("program")),
        (
            replace_once(
                TWELVE,
                no_earner,
                "[[programs]]\nkey = \"no_earner\"\nkind = \"per_person\"\nrank = 0\namount_per_person_micros = 0\nrecipients = \"no_earner_at_opening\"\n",
            ),
            profile("program"),
        ),
        (
            replace_once(
                TWELVE,
                no_earner,
                "[[programs]]\nhalf_periods = 13\nkey = \"no_earner\"\nkind = \"after_layoff\"\nrank = 0\nrecipients = \"no_earner_at_opening\"\nwage_share_bps = 5000\n",
            ),
            profile("program"),
        ),
        (TWELVE.replace("recipients = \"no_earner_at_opening\"", "recipients = \"collective_residence_at_opening\""), profile("program")),
        (TWELVE.replace("food_labor_hours_per_batch = 16", "food_labor_hours_per_batch = 0"), profile("grain basis")),
        (TWELVE.replace("food_grams_per_unit = 14000", "food_grams_per_unit = 0"), profile("grain basis")),
        (TWELVE.replace("food_output_units_per_batch = 16", "food_output_units_per_batch = 0"), profile("grain basis")),
        (TWELVE.replace("food_units_per_person = 1", "food_units_per_person = 0"), profile("grain basis")),
        (TWELVE.replace("operating_income_tax_share_bps = 2654", "operating_income_tax_share_bps = 10001"), profile("fund")),
        (TWELVE.replacen("food = 4, ", "", 1), profile("workers_per_machine")),
    ];
    for (index, (changed, expected)) in cases.into_iter().enumerate() {
        assert_ne!(changed, TWELVE, "case {index} must change the input");
        let got = NationalGamePolicy::parse(&changed);
        assert_eq!(got, Err(expected), "case {index}");
    }
    // A want's own refusals, on a scenario with the needs alone and a handling row for the good.
    let base = without_wants(TWELVE);
    let with_handling = replace_once(
        &base,
        "[commodity.consumer_goods]\n",
        "[commodity.consumer_goods]\nhandling_hours = 1\nhandling_units = 1\n",
    );
    let want = |good: &str, units: u32| {
        format!(
            "{with_handling}\n[[household_wants]]\ngood = \"{good}\"\ntier = \"comfort\"\nbasis = \"persons\"\nunits_per_basis = {units}\n"
        )
    };
    NationalGamePolicy::parse(&want("consumer_goods", 1)).expect("the valid want");
    for (good, units) in [
        ("consumer_goods", 0),
        ("no_such", 1),
        ("resource_deposit", 1),
    ] {
        expect_error_on(
            &want(good, units),
            NationalGamePolicyError::HouseholdNeed(good.to_owned()),
        );
    }
    // A handling row on a good that no need or want names.
    expect_error_on(&with_handling, NationalGamePolicyError::Shape);
}

const WANTS: &str = "\n[[household_wants]]\ngood = \"leisure\"\ntier = \"luxury\"\nbasis = \"persons\"\nunits_per_basis = 2\n\n[[household_wants]]\ngood = \"consumer_goods\"\ntier = \"comfort\"\nbasis = \"households\"\nunits_per_basis = 1\n";

#[test]
fn a_want_is_read_in_tier_and_key_order() {
    // The needs alone; consumer goods are a storable good the wants name, so they take a handling row.
    let base = without_wants(TWELVE);
    let with_wants = replace_once(
        &base,
        "[commodity.consumer_goods]\n",
        "[commodity.consumer_goods]\nhandling_hours = 1\nhandling_units = 1\n",
    ) + WANTS;
    let policy = NationalGamePolicy::parse(&with_wants).expect("two wants");
    let wants: Vec<_> = policy
        .household_wants
        .iter()
        .map(|w| (w.tier, w.key.as_str(), w.units_per_basis))
        .collect();
    assert_eq!(
        wants,
        [
            (WantTier::Comfort, "consumer_goods", 1),
            (WantTier::Luxury, "leisure", 2)
        ]
    );
    // Without its handling row the wanted shop good is refused.
    expect_error_on(&(base.clone() + WANTS), NationalGamePolicyError::Shape);
    let equipment = base
        + "\n[[household_wants]]\ngood = \"equipment\"\ntier = \"comfort\"\nbasis = \"persons\"\nunits_per_basis = 1\n";
    expect_error_on(
        &equipment,
        NationalGamePolicyError::HouseholdNeed("equipment".to_owned()),
    );
    let twice = with_wants.clone()
        + &WANTS
            .replace("leisure", "consumer_goods")
            .replace("luxury", "comfort");
    expect_error_on(
        &twice,
        NationalGamePolicyError::HouseholdNeed("consumer_goods".to_owned()),
    );
}

#[test]
fn luxury_scales_and_place_services_are_read() {
    let bare = without_luxury_scales(TWELVE);
    let scales = |entries: &str| format!("{bare}\n[luxury_scale]\nby_account = {entries}\n");
    let policy =
        NationalGamePolicy::parse(&scales("{ \"26163:earning-owner\" = 12500 }")).expect("a scale");
    assert_eq!(
        policy.luxury_scales,
        [GameLuxuryScale {
            place: "26163".to_owned(),
            key: HouseholdBudgetKey::EarningOwner,
            bps: 12_500
        }]
    );
    expect_error(
        &scales("{ \"26163:earning-owner\" = 10000 }"),
        profile("luxury_scale"),
    );
    expect_error(
        &scales("{ \"26163:earning-owner\" = 1000001 }"),
        profile("luxury_scale"),
    );
    expect_error(
        &scales("{ \"26163:no-such-key\" = 12500 }"),
        NationalGamePolicyError::Location,
    );
    let policy = NationalGamePolicy::parse(&scales(
        "{ \"01073/below:earning-owner\" = 12500, \"canada:pooled-external\" = 20000 }",
    ))
    .expect("a part's label");
    let places: Vec<_> = policy
        .luxury_scales
        .iter()
        .map(|s| s.place.as_str())
        .collect();
    assert_eq!(places, ["01073/below", "canada"]);
    expect_error(
        &scales("{ \"01073/north:earning-owner\" = 12500 }"),
        NationalGamePolicyError::Location,
    );
    let services = TWELVE.replace(
        "place_services = [\"household_services\", \"housing\", \"public_provision\"]",
        "place_services = [\"food\"]",
    );
    expect_error(&services, profile("place_services"));
    let twice = TWELVE.replace(
        "place_services = [\"household_services\", \"housing\", \"public_provision\"]",
        "place_services = [\"housing\", \"housing\"]",
    );
    expect_error(&twice, profile("place_services"));
}

// ---- Task 1b of stage 5: the keys the rulings of 26 November add (schema 8) ----

/// The rebuilt scenario with its crossing service replaced by `list`; its shares stay as written.
fn with_crossing(list: &str) -> String {
    replace_once(
        TWELVE,
        "crossing_services = [\"business_services\"]",
        &format!("crossing_services = {list}"),
    )
}

#[test]
fn the_keys_of_26_november_are_refused_under_schema_7() {
    let at = |anchor: &str, add: &str| {
        let changed = SOURCE.replacen(anchor, &format!("{anchor}{add}"), 1);
        assert_ne!(changed, SOURCE, "{anchor}");
        changed
    };
    let cases = [
        at(
            "[markets]\n",
            "crossing_services = [\"business_services\"]\n",
        ),
        at("[markets]\n", "country_services = [\"utility\"]\n"),
        format!("{SOURCE}\n[[place_grants]]\npart = \"26163\"\namount_per_period_micros = 1\n"),
    ];
    for changed in cases {
        assert_eq!(
            NationalGamePolicy::parse(&changed),
            Err(NationalGamePolicyError::Shape),
            "{changed:.0}"
        );
    }
}

/// A good whose real sellers are named: each region's part of what comes from abroad, the whole of it and no more.
#[test]
fn a_named_goods_origins_add_up_to_the_whole() {
    use ForeignCounterpart::{Canada, LatinAmericaCaribbean, Mexico, SubSaharanAfrica};
    let row = "copper = { canada = 1951, latin_america_caribbean = 7154, mexico = 539, sub_saharan_africa = 356 }";
    let policy = NationalGamePolicy::parse(TWELVE).expect("the rebuilt scenario");
    let origins = policy.import_origins("copper").expect("copper's sellers");
    assert_eq!(
        origins
            .iter()
            .map(|(at, bps)| (*at, *bps))
            .collect::<Vec<_>>(),
        [
            (Canada, 1_951),
            (Mexico, 539),
            (LatinAmericaCaribbean, 7_154),
            (SubSaharanAfrica, 356),
        ]
    );
    assert_eq!(policy.import_origins("food"), None);
    let refused = NationalGamePolicyError::Profile("import_origins".to_owned());
    for new in [
        "copper = { canada = 1951, latin_america_caribbean = 7154 }",
        "copper = { canada = 0, latin_america_caribbean = 10000 }",
        "copper = { chile = 10000 }",
        "housing = { canada = 10000 }",
    ] {
        assert_eq!(
            NationalGamePolicy::parse(&replace_once(TWELVE, row, new)).err(),
            Some(refused.clone()),
            "{new}"
        );
    }
    // Without the table no good names its sellers.
    let bare = remove_block(TWELVE, "[markets.import_origins]");
    let policy = NationalGamePolicy::parse(&bare).expect("the table is not required");
    assert_eq!(policy.import_origins("copper"), None);
}

#[test]
fn a_crossing_service_has_its_shares() {
    let policy = NationalGamePolicy::parse(&with_crossing("[\"business_services\"]"))
        .expect("a crossing service with its shares");
    assert_eq!(policy.crossing_services, ["business_services"]);
    let GameProcurement::ByProduct { import_bps, .. } = &policy.markets.procurement else {
        panic!("schema 8 procurement is by product");
    };
    assert_eq!(import_bps.len(), 13);
    assert_eq!(import_bps["business_services"], 357);
    let canada = &policy.counterparts[&ForeignCounterpart::Canada];
    let export = canada.export_bps.as_ref().expect("export shares");
    assert_eq!(export.len(), 13);
    assert_eq!(export["business_services"], 1_492);

    let ok = with_crossing("[\"business_services\"]");
    expect_error_on(
        &ok.replacen(
            "import_bps = { business_services = 357, ",
            "import_bps = { ",
            1,
        ),
        profile("import_bps"),
    );
    expect_error_on(
        &ok.replacen(
            "export_bps = { business_services = 1492, ",
            "export_bps = { ",
            1,
        ),
        profile("export_bps"),
    );
    // A share of a service that crosses nowhere.
    // Its export shares go too, which the check of the exports would refuse first.
    let uncrossed = replace_once(TWELVE, "crossing_services = [\"business_services\"]\n", "")
        .lines()
        .map(|line| {
            if line.starts_with("export_bps = {") {
                let at = line.find("business_services = ").expect("its export share");
                let end = at + line[at..].find(", ").expect("a next share") + 2;
                let mut changed = line.to_owned();
                changed.replace_range(at..end, "");
                changed
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    expect_error_on(&uncrossed, profile("import_bps"));
    expect_error_on(&with_crossing("[\"food\"]"), profile("crossing_services"));
    expect_error_on(
        &with_crossing("[\"leisure\", \"leisure\"]"),
        profile("crossing_services"),
    );
}

fn expect_error_on(changed: &str, expected: NationalGamePolicyError) {
    assert_eq!(NationalGamePolicy::parse(changed), Err(expected));
}

#[test]
fn country_services_are_read_sorted() {
    let with = |list: &str| {
        replace_once(
            TWELVE,
            "country_services = [\"business_services\", \"leisure\", \"utility\"]",
            &format!("country_services = {list}"),
        )
    };
    let policy =
        NationalGamePolicy::parse(&with("[\"utility\", \"business_services\", \"leisure\"]"))
            .expect("country services");
    assert_eq!(
        policy.country_services,
        ["business_services", "leisure", "utility"]
    );
    expect_error_on(&with("[\"housing\"]"), profile("country_services"));
    expect_error_on(&with("[\"materials\"]"), profile("country_services"));
    expect_error_on(&with("[\"no_such\"]"), profile("country_services"));
    expect_error_on(
        &with("[\"utility\", \"utility\"]"),
        profile("country_services"),
    );
}

/// ADR403: what each dependency is owed a year is read by its code, and a row that names no dependency, owes one
/// nothing, or holds another kind's figure is refused.
#[test]
fn yearly_sums_by_dependency_are_read() {
    let row = |sums: &str| {
        format!(
            "{TWELVE}\n[[programs]]\nkey = \"dependency_pensions\"\nkind = \"yearly_by_dependency\"\nrank = 0\nrecipients = \"dependency_at_opening\"\ndollars_a_year = {sums}\n"
        )
    };
    let policy = NationalGamePolicy::parse(&row("{ \"630\" = 13, \"016\" = 2 }")).expect("a row");
    let program = policy
        .programs
        .iter()
        .find(|program| program.key == "dependency_pensions")
        .expect("the program");
    assert_eq!(
        program.recipients,
        GameProgramRecipients::DependencyAtOpening
    );
    let dollars = |whole: i128| Currency::from_micro_units(whole * 1_000_000);
    assert_eq!(
        program.terms,
        GameProgramTerms::YearlyByDependency {
            a_year: BTreeMap::from([
                (UsDependency::PuertoRico, dollars(13)),
                (UsDependency::AmericanSamoa, dollars(2)),
            ])
        }
    );
    expect_error_on(&row("{}"), profile("program"));
    expect_error_on(&row("{ \"630\" = 0 }"), profile("program"));
    expect_error_on(&row("{ \"840\" = 1 }"), NationalGamePolicyError::Location);
    expect_error_on(
        &format!("{}share_bps = 1\n", row("{ \"630\" = 1 }")),
        NationalGamePolicyError::Shape,
    );
}

#[test]
fn own_needs_rows_are_read() {
    let residence = "\n[[programs]]\nkey = \"residence\"\nkind = \"own_needs\"\nrank = 0\nshare_bps = 10000\nrecipients = \"collective_residence_at_opening\"\n";
    let policy = NationalGamePolicy::parse(TWELVE).expect("three rows");
    assert_eq!(policy.programs.len(), 3);
    assert_eq!(
        policy.programs[2].terms,
        GameProgramTerms::OwnNeeds { share_bps: 10_000 }
    );
    assert_eq!(
        policy.programs[2].recipients,
        GameProgramRecipients::CollectiveResidenceAtOpening
    );
    let no_earner = "[[programs]]\nkey = \"no_earner\"\nkind = \"own_needs\"\nrank = 0\nrecipients = \"no_earner_at_opening\"\nshare_bps = 10000\n";
    let own = replace_once(
        TWELVE,
        no_earner,
        &no_earner.replace("share_bps = 10000", "share_bps = 9000"),
    );
    let policy = NationalGamePolicy::parse(&own).expect("own needs for no earner");
    assert_eq!(
        policy.programs[1].terms,
        GameProgramTerms::OwnNeeds { share_bps: 9_000 }
    );
    for bps in ["0", "100001"] {
        expect_error_on(
            &own.replace("share_bps = 9000", &format!("share_bps = {bps}")),
            profile("program"),
        );
    }
    // The text's own residence row taken out, then put back as a kind that does not fit it.
    let without_residence = remove_block(TWELVE, "[[programs]]\nkey = \"residence\"");
    for kind in ["per_person_by_place", "per_person"] {
        let changed = residence.replace("own_needs", kind);
        expect_error_on(&format!("{without_residence}{changed}"), profile("program"));
    }
    expect_error_on(
        &own.replace(
            "share_bps = 9000",
            "share_bps = 9000\namount_per_person_micros = 1",
        ),
        NationalGamePolicyError::Shape,
    );
    expect_error_on(
        &own.replace("share_bps = 9000", "share_bps = 9000\nhalf_periods = 1"),
        NationalGamePolicyError::Shape,
    );
    expect_error_on(
        &own.replace("share_bps = 9000\n", ""),
        NationalGamePolicyError::Shape,
    );
    expect_error_on(
        &own.replace("share_bps = 9000", "share_bps = 9000\namounts_micros = {}"),
        NationalGamePolicyError::Syntax,
    );
    let no_no_earner = remove_block(TWELVE, "[[programs]]\nkey = \"no_earner\"");
    expect_error_on(&no_no_earner, NationalGamePolicyError::Shape);
}

#[test]
fn a_text_of_schema_8_between_the_old_and_the_new_ceiling_parses() {
    let mut text = TWELVE.to_owned();
    while text.len() < 300_000 {
        let room = 300_000 - text.len();
        let line = "# padding\n";
        text.push_str(&line[..room.min(line.len())]);
    }
    assert_eq!(text.len(), 300_000);
    NationalGamePolicy::parse(&text).expect("300,000 bytes of schema 8 parse");
    NationalGamePolicy::from_captured_bytes(text.as_bytes()).expect("captured, the same");
}

#[test]
fn a_policy_of_schema_8_may_be_larger() {
    let padded = |text: &str, to: usize| {
        let mut out = text.to_owned();
        while out.len() < to {
            let line = "# padding\n";
            let room = to - out.len();
            out.push_str(&line[..room.min(line.len())]);
        }
        assert_eq!(out.len(), to);
        out
    };
    assert_eq!(MAX_POLICY_BYTES, 65_536);
    assert_eq!(MAX_POLICY_BYTES_SCHEMA_8, 1_048_576);
    let big = padded(TWELVE, 70_000);
    NationalGamePolicy::parse(&big).expect("schema 8 may pass 65,536 bytes");
    NationalGamePolicy::from_captured_bytes(big.as_bytes()).expect("captured, the same");
    let top = padded(TWELVE, MAX_POLICY_BYTES_SCHEMA_8);
    NationalGamePolicy::parse(&top).expect("the bound itself");
    let over = padded(TWELVE, MAX_POLICY_BYTES_SCHEMA_8 + 1);
    expect_error_on(&over, NationalGamePolicyError::Bounds);
    assert_eq!(
        NationalGamePolicy::from_captured_bytes(over.as_bytes()),
        Err(NationalGamePolicyError::Bounds)
    );
    let old = padded(SOURCE, 70_000);
    expect_error_on(&old, NationalGamePolicyError::Bounds);
    assert_eq!(
        NationalGamePolicy::from_captured_bytes(old.as_bytes()),
        Err(NationalGamePolicyError::Bounds)
    );
    let junk = "x = [".to_owned() + &"\n".repeat(70_000);
    expect_error_on(&junk, NationalGamePolicyError::Bounds);
    assert_eq!(
        NationalGamePolicy::from_captured_bytes(junk.as_bytes()),
        Err(NationalGamePolicyError::Bounds)
    );
    let mut not_utf8 = vec![0xff_u8; 70_000];
    not_utf8[0] = b'#';
    assert_eq!(
        NationalGamePolicy::from_captured_bytes(&not_utf8),
        Err(NationalGamePolicyError::Bounds)
    );
    // A small text keeps today's result.
    assert_eq!(
        NationalGamePolicy::from_captured_bytes(&[0xff]),
        Err(NationalGamePolicyError::Syntax)
    );
}

#[test]
fn a_part_s_share_and_grant_are_read() {
    // The scenario's own shares and grants taken out, and the test's put in their place.
    let shares_at = TWELVE.find("\nshare_by_part = ").expect("its shares") + 1;
    let shares_end = shares_at + TWELVE[shares_at..].find('\n').expect("eol") + 1;
    let mut fund = without_grants(TWELVE);
    fund.replace_range(
        shares_at..shares_end,
        "share_by_part = { \"26163\" = 2600, \"01073/below\" = 0 }\n",
    );
    let grants = |rows: &[(&str, i128)]| {
        let tables = rows
            .iter()
            .map(|(part, micros)| {
                format!(
                    "\n[[place_grants]]\npart = \"{part}\"\namount_per_period_micros = {micros}\n"
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!("{fund}{tables}")
    };
    let policy =
        NationalGamePolicy::parse(&grants(&[("26163", 5_000_000), ("01073/below", 7_000_000)]))
            .expect("shares and grants");
    let fund_policy = policy.fund.as_ref().expect("a fund");
    assert_eq!(
        fund_policy.share_by_part,
        BTreeMap::from([("01073/below".to_owned(), 0), ("26163".to_owned(), 2_600)])
    );
    assert_eq!(
        policy.place_grants,
        [
            GamePlaceGrant {
                part: "01073/below".to_owned(),
                amount_per_period: Currency::from_micro_units(7_000_000)
            },
            GamePlaceGrant {
                part: "26163".to_owned(),
                amount_per_period: Currency::from_micro_units(5_000_000)
            },
        ]
    );
    expect_error_on(
        &fund.replace("\"26163\" = 2600", "\"26163\" = 10001"),
        profile("fund"),
    );
    expect_error_on(
        &fund.replace("\"26163\" = 2600", "\"canada\" = 2600"),
        NationalGamePolicyError::Location,
    );
    expect_error_on(&grants(&[("26163", 0)]), profile("place_grants"));
    expect_error_on(
        &grants(&[("26163", 1), ("26163", 2)]),
        profile("place_grants"),
    );
    expect_error_on(
        &grants(&[("01073/north", 1)]),
        NationalGamePolicyError::Location,
    );
}

/// The side file beside the rebuilt scenario (Task 12 of the shared custom plan).
const OPENING_CUSTOM: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../content/scenarios/national-rebuilt/opening-custom.toml"
));

#[test]
fn the_side_file_switches_shared_custom_on() {
    let joined = format!("{TWELVE}\n{OPENING_CUSTOM}");
    let policy = NationalGamePolicy::parse(&joined).expect("the defines and the side file admit");
    let table = policy
        .opening_custom
        .expect("the side file holds the table");
    assert!(table.shared);
    assert_eq!(
        (table.room_ppm, table.country_pace),
        (Some(3000), Some(false))
    );
    // Merchants that plan with room (PER-370) plan with the room the opening paces its shops with.
    assert_eq!(
        table.room_ppm.map(u64::from),
        Some(babylon_material_circuit::MERCHANTS_PLAN_ROOM_PPM)
    );
    // The recorder's table: nine products for each place, each pair once, rows sorted by place then product.
    assert!(
        !table.demand.is_empty(),
        "the side file holds no demand row"
    );
    assert_eq!(table.demand.len() % 9, 0);
    let pairs: Vec<(&str, &str)> = table
        .demand
        .iter()
        .map(|row| (row.place.as_str(), row.product.as_str()))
        .collect();
    assert!(
        pairs.windows(2).all(|two| two[0] < two[1]),
        "rows are not sorted or repeat a pair"
    );
    let places: BTreeSet<&str> = pairs.iter().map(|pair| pair.0).collect();
    assert_eq!(table.demand.len(), places.len() * 9);
    // The recorder's cash rows: one a household, sorted by household, no name twice.
    assert!(!table.cash.is_empty(), "the side file holds no cash row");
    assert!(
        table
            .cash
            .windows(2)
            .all(|two| two[0].household < two[1].household),
        "cash rows are not sorted or repeat a household"
    );
    // Without the side file there is no table, and the policy is the one the defines alone give.
    let alone = NationalGamePolicy::parse(TWELVE).expect("the rebuilt defines admit");
    assert_eq!(alone.opening_custom, None);
    let off = format!("{TWELVE}\n[opening_custom]\nshared = false\n");
    let off = NationalGamePolicy::parse(&off).expect("a switch that is off admits");
    assert_eq!(off.opening_custom.map(|table| table.shared), Some(false));
}

/// The table of the economy abroad beside the rebuilt scenario.
const ABROAD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../content/scenarios/national-rebuilt/abroad.toml"
));

/// The tuned numbers of `[pace]`, which the politics abroad read.
const PACE: &str = r#"
[pace.police_abroad]
value = 230
unit = "a unit"
target = "a target"
reason = "a reason"
record = "a record"

[pace.movements_abroad]
value = 12
unit = "a unit"
target = "a target"
reason = "a reason"
record = "a record"
"#;

/// The police abroad and the size a movement opens with are read from `[pace]`, each with its reason beside it; the
/// politics abroad are refused without the table, and a number without its reason is refused.
#[test]
fn the_politics_abroad_read_their_tuned_numbers_from_the_pace_table() {
    let read = |pace: &str| NationalGamePolicy::parse(&format!("{TWELVE}\n{ABROAD}\n{pace}"));
    let politics = read(PACE)
        .expect("the defines and the tables admit")
        .abroad_politics
        .expect("the politics abroad");
    assert_eq!(
        (politics.police_bps, politics.opening_members_per_million),
        (230, 12)
    );
    assert!(read("").is_err());
    assert!(read(&PACE.replacen("\"a reason\"", "\" \"", 1)).is_err());
    assert!(read(&PACE.replacen("value = 230", "value = 10001", 1)).is_err());
}

/// One row of `[pace]` on how long the sites of some trades take, as text.
fn site_row(name: &str, trades: &str, value: u32) -> String {
    format!(
        "[pace.{name}]\ntrades = [{trades}]\nvalue = {value}\nunit = \"turns\"\ntarget = \"a target\"\n\
         reason = \"a reason\"\nrecord = \"a record\"\n"
    )
}

/// D261230-a-new-site-takes-time: a row named `site_...` gives its trades the turns of a new site, and 0 is none:
/// such a trade is still reckoned over a year (D261230-a-machine-is-reckoned-over-a-year). A scenario without such a row builds no site.
#[test]
fn the_turns_of_a_new_site_are_read_by_trade_from_the_pace_table() {
    let text = |rows: &str| format!("{TWELVE}\n{ABROAD}\n{PACE}\n{rows}");
    let turns = |rows: &str| {
        NationalGamePolicy::parse(&text(rows))
            .expect("the rows admit")
            .site_turns
    };
    assert!(turns("").is_empty());
    let mines = site_row("site_mines", "\"extraction\"", 16);
    let both = format!(
        "{mines}{}",
        site_row("site_factories", "\"manufacturing\", \"food\"", 6)
    );
    assert_eq!(
        turns(&both),
        BTreeMap::from([
            (EconomicFunction::Extraction, 16),
            (EconomicFunction::Manufacturing, 6),
            (EconomicFunction::Food, 6),
        ])
    );
    assert_eq!(
        turns(&site_row("site_mines", "\"extraction\"", 0)),
        BTreeMap::from([(EconomicFunction::Extraction, 0)])
    );
    for (row, rows) in [
        ("mines", site_row("mines", "\"extraction\"", 16)),
        ("site_mines", site_row("site_mines", "", 16)),
        ("site_mines", site_row("site_mines", "\"moons\"", 16)),
        ("site_mines", site_row("site_mines", "\"extraction\"", 261)),
        ("site_mines", mines.replacen("\"a reason\"", "\" \"", 1)),
        (
            "site_wells",
            format!("{mines}{}", site_row("site_wells", "\"extraction\"", 6)),
        ),
    ] {
        expect_error_on(&text(&rows), profile(&format!("pace.{row}")));
    }
}

/// ADR471: a region's own rate on operating income comes with the share of its output that it is solved for and
/// where that share is published, one row a region. The scenario without the table has none.
#[test]
fn a_region_s_own_tax_rate_is_read_with_its_source() {
    let joined = format!("{TWELVE}\n{ABROAD}\n{PACE}");
    let policy = NationalGamePolicy::parse(&joined).expect("the defines and the table admit");
    let rates = &policy.abroad_operating_income_tax_bps;
    assert_eq!(
        rates.keys().collect::<Vec<_>>(),
        [&ForeignCounterpart::SubSaharanAfrica]
    );
    let alone = NationalGamePolicy::parse(TWELVE).expect("the rebuilt defines admit");
    assert!(alone.abroad_operating_income_tax_bps.is_empty());
    let table = |rows: &str| format!("{TWELVE}\n{rows}");
    let row = |region: &str, rate: u32, share: u32, source: &str| {
        format!(
            "[[abroad.tax]]\nregion = \"{region}\"\nevidence_class = \"Derived\"\n\
             operating_income_tax_bps = {rate}\nshare_of_output_bps = {share}\n\
             share_source = \"{source}\"\n"
        )
    };
    let read = NationalGamePolicy::parse(&table(&row("mexico", 3_000, 1_700, "a table")))
        .expect("a region's row admits");
    assert_eq!(
        read.abroad_operating_income_tax_bps,
        BTreeMap::from([(ForeignCounterpart::Mexico, 3_000)])
    );
    let twice = row("mexico", 3_000, 1_700, "a table");
    for refused in [
        format!("{twice}{twice}"),
        row("nowhere", 3_000, 1_700, "a table"),
        row("mexico", 0, 1_700, "a table"),
        row("mexico", 10_000, 1_700, "a table"),
        row("mexico", 3_000, 0, "a table"),
        row("mexico", 3_000, 1_700, " "),
        twice.replace("Derived", "Observed"),
    ] {
        expect_error_on(&table(&refused), profile("abroad.tax"));
    }
}

/// One demand row of the side file's table, as text.
fn demand_row(place: &str, product: &str, units: u64) -> String {
    format!("[[opening_custom.demand]]\nplace = \"{place}\"\nproduct = \"{product}\"\nunits = {units}\n")
}

#[test]
fn the_table_is_refused_under_schema_7() {
    let table = "\n[opening_custom]\nshared = true\n";
    assert_eq!(
        NationalGamePolicy::parse(&format!("{SOURCE}{table}")),
        Err(NationalGamePolicyError::Shape)
    );
    expect_error_on(
        &format!("{TWELVE}\n[opening_custom]\n"),
        NationalGamePolicyError::Syntax,
    );
    expect_error_on(
        &format!("{TWELVE}{table}unknown = 1\n"),
        NationalGamePolicyError::Syntax,
    );
}

#[test]
fn the_table_of_day_one_demand_is_admitted_whole_or_absent() {
    let head = "\n[opening_custom]\nshared = true\n";
    let with =
        |settings: &str, rows: &[String]| format!("{TWELVE}{head}{settings}{}", rows.concat());
    let row = demand_row("26163", "food", 7);
    let policy = NationalGamePolicy::parse(&with(
        "room_ppm = 3000\ncountry_pace = true\n",
        &[row.clone(), demand_row("26163", "housing", 0)],
    ))
    .expect("a whole table admits");
    let table = policy.opening_custom.expect("the table");
    assert_eq!(
        (table.room_ppm, table.country_pace),
        (Some(3000), Some(true))
    );
    assert_eq!(table.demand.len(), 2);
    assert_eq!(table.demand[0].units, 7);
    // The settings alone, the rows alone, a half of each: refused.
    for text in [
        with("room_ppm = 3000\ncountry_pace = true\n", &[]),
        with("room_ppm = 3000\n", std::slice::from_ref(&row)),
        with("country_pace = true\n", std::slice::from_ref(&row)),
        with("", std::slice::from_ref(&row)),
    ] {
        expect_error_on(&text, profile("opening_custom"));
    }
    // A pair twice, an unknown product, a product of public provision, a room out of its range.
    for text in [
        with(
            "room_ppm = 3000\ncountry_pace = true\n",
            &[row.clone(), demand_row("26163", "food", 9)],
        ),
        with(
            "room_ppm = 3000\ncountry_pace = true\n",
            &[demand_row("26163", "grain", 1)],
        ),
        with(
            "room_ppm = 3000\ncountry_pace = true\n",
            &[demand_row("26163", "public_provision", 1)],
        ),
        with(
            "room_ppm = 20001\ncountry_pace = true\n",
            std::slice::from_ref(&row),
        ),
    ] {
        expect_error_on(&text, profile("opening_custom"));
    }
    let top = NationalGamePolicy::parse(&with(
        "room_ppm = 20000\ncountry_pace = false\n",
        std::slice::from_ref(&row),
    ))
    .expect("the largest room admits");
    assert_eq!(top.opening_custom.map(|t| t.room_ppm), Some(Some(20_000)));
    // A table nothing reads (the switch is off) is refused too.
    expect_error_on(
        &format!("{TWELVE}\n[opening_custom]\nshared = false\nroom_ppm = 3000\ncountry_pace = true\n{row}"),
        profile("opening_custom"),
    );
}

/// One cash row of the side file's table, as text.
fn cash_row(household: &str, micros: u64) -> String {
    format!("[[opening_custom.cash]]\nhousehold = \"{household}\"\nmicros = {micros}\n")
}

#[test]
fn the_cash_table_is_admitted_sorted_and_whole_on_its_own() {
    let head = "\n[opening_custom]\nshared = true\n";
    let rows = [cash_row("wayne-b", 7), cash_row("wayne-a", 0)].concat();
    // Cash rows stand without demand rows and without the settings; they are kept sorted by household.
    let policy =
        NationalGamePolicy::parse(&format!("{TWELVE}{head}{rows}")).expect("cash rows admit");
    let table = policy.opening_custom.expect("the table");
    let names: Vec<_> = table
        .cash
        .iter()
        .map(|row| (row.household.as_str(), row.micros))
        .collect();
    assert_eq!(names, [("wayne-a", 0), ("wayne-b", 7)]);
    assert_eq!(
        (table.room_ppm, table.country_pace, table.demand.len()),
        (None, None, 0)
    );
    // Together with a whole demand table they admit too.
    let both = format!(
        "{TWELVE}{head}room_ppm = 3000\ncountry_pace = true\n{}{rows}",
        demand_row("26163", "food", 7)
    );
    let table = NationalGamePolicy::parse(&both)
        .expect("both admit")
        .opening_custom
        .expect("table");
    assert_eq!((table.cash.len(), table.demand.len()), (2, 1));
    // A name twice, rows without the switch, a negative sum, a row without its money.
    for text in [
        format!(
            "{TWELVE}{head}{}{}",
            cash_row("wayne-a", 1),
            cash_row("wayne-a", 2)
        ),
        format!("{TWELVE}\n[opening_custom]\nshared = false\n{rows}"),
    ] {
        expect_error_on(&text, profile("opening_custom"));
    }
    for text in [
        format!("{TWELVE}{head}[[opening_custom.cash]]\nhousehold = \"a\"\nmicros = -1\n"),
        format!("{TWELVE}{head}[[opening_custom.cash]]\nhousehold = \"a\"\n"),
    ] {
        expect_error_on(&text, NationalGamePolicyError::Syntax);
    }
}

/// PER-371: the adjusted economy is one campaign setting of the rebuilt country, off unless the defines turn
/// it on, and no setting of an older schema.
#[test]
fn the_economy_adjustment_setting_is_off_unless_the_defines_turn_it_on() {
    for shipped in [SOURCE, TWELVE] {
        assert!(
            !NationalGamePolicy::parse(shipped)
                .expect("national policy")
                .economy_adjustment,
            "a shipped world must not ask for the adjusted economy"
        );
    }
    let on = format!("{TWELVE}\n[economy_adjustment]\nenabled = true\n");
    assert!(
        NationalGamePolicy::parse(&on)
            .expect("the setting parses")
            .economy_adjustment
    );
    let off = format!("{TWELVE}\n[economy_adjustment]\nenabled = false\n");
    assert!(
        !NationalGamePolicy::parse(&off)
            .expect("the setting parses")
            .economy_adjustment
    );
    let unknown = format!("{TWELVE}\n[economy_adjustment]\nenabled = true\nrules = 7\n");
    assert!(
        NationalGamePolicy::parse(&unknown).is_err(),
        "an unknown key in the setting refuses"
    );
    for written in ["true", "false"] {
        expect_error_on(
            &format!("{SOURCE}\n[economy_adjustment]\nenabled = {written}\n"),
            NationalGamePolicyError::Profile("economy_adjustment".to_owned()),
        );
    }
}

/// ADR470: the other ways a class of cargo may go are the scenario's to write; a class unknown, named twice or named
/// as its own other way refuses.
#[test]
fn the_other_ways_of_a_class_of_cargo_are_the_scenarios_to_write() {
    let written = |table: &str| format!("{TWELVE}\n[freight.cargo.dry_bulk]\n{table}\n");
    assert!(NationalGamePolicy::parse(TWELVE)
        .expect("national policy")
        .freight
        .cargo
        .is_empty());
    let policy = NationalGamePolicy::parse(&written(
        "also_by = [\"crude_oil\"]\nlast_leg = \"general\"",
    ))
    .expect("the other ways parse");
    assert_eq!(policy.freight.cargo.len(), 1);
    for refused in [
        "also_by = [\"by_mule\"]",
        "also_by = [\"dry_bulk\"]",
        "also_by = [\"crude_oil\", \"crude_oil\"]",
        "also_by = [\"general\"]\nlast_leg = \"general\"",
        "also_by = []\nlast_leg = \"dry_bulk\"",
    ] {
        expect_error_on(
            &written(refused),
            NationalGamePolicyError::Profile("freight".to_owned()),
        );
    }
}

/// ADR405: goods go by cost exactly under the adjusted economy, unless the scenario writes the way itself.
#[test]
fn the_way_goods_go_is_the_adjusted_economys_unless_the_scenario_writes_it() {
    let by_cost = |table: &str| {
        NationalGamePolicy::parse(&format!("{TWELVE}\n{table}"))
            .expect("the way parses")
            .freight
            .way
            == GameGoodsWay::LeastCost
    };
    let adjusted = "[economy_adjustment]\nenabled = true\n";
    let least_cost = "[freight]\nway = \"least_cost\"\n";
    let fewest_links = "[freight]\nway = \"fewest_links\"\n";
    assert!(!by_cost(""));
    assert!(by_cost(adjusted));
    assert!(by_cost(least_cost));
    assert!(!by_cost(&format!("{fewest_links}{adjusted}")));
    for refused in [
        format!("{TWELVE}\n[freight]\nway = \"by_mule\"\n"),
        format!("{SOURCE}\n{least_cost}"),
    ] {
        expect_error_on(
            &refused,
            NationalGamePolicyError::Profile("freight".to_owned()),
        );
    }
}

const MECHANIZATION: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../content/scenarios/national-rebuilt/mechanization.toml"
));

/// PER-388: mechanization on reinvestment is admitted only with its switch and its table together, the switch
/// under `[economy_adjustment]` and the table the side file `mechanization.toml`, both of the rebuilt country.
#[test]
fn mechanization_is_admitted_only_with_the_switch() {
    let adjusted =
        |switch: &str| format!("{TWELVE}\n[economy_adjustment]\nenabled = true\n{switch}");
    let designed = GameMechanization {
        hours_cut_bps: 1_000,
        cost_cut_bps: 200,
        unlock_share_bps: 1_000,
        floor_hours_bps: 2_500,
    };
    let on = format!(
        "{}\n{MECHANIZATION}",
        adjusted("mechanize_on_reinvest = true\n")
    );
    assert_eq!(
        NationalGamePolicy::parse(&on)
            .expect("the switch and its table parse")
            .mechanization,
        Some(designed)
    );
    for shipped in [SOURCE, TWELVE] {
        assert_eq!(
            NationalGamePolicy::parse(shipped)
                .expect("national policy")
                .mechanization,
            None
        );
    }
    let off = adjusted("mechanize_on_reinvest = false\n");
    assert_eq!(
        NationalGamePolicy::parse(&off)
            .expect("the switch off parses")
            .mechanization,
        None
    );
    let refused = NationalGamePolicyError::Profile("mechanization".to_owned());
    // The switch without its table, and the table without the switch, absent or off.
    expect_error_on(&adjusted("mechanize_on_reinvest = true\n"), refused.clone());
    expect_error_on(
        &format!("{}\n{MECHANIZATION}", adjusted("")),
        refused.clone(),
    );
    expect_error_on(&format!("{off}\n{MECHANIZATION}"), refused.clone());
    expect_error_on(&format!("{TWELVE}\n{MECHANIZATION}"), refused.clone());
    // A table that is not Designed, or whose terms leave their bounds.
    let table = |old: &str, new: &str| {
        format!(
            "{}\n{}",
            adjusted("mechanize_on_reinvest = true\n"),
            replace_once(MECHANIZATION, old, new)
        )
    };
    expect_error_on(
        &table(
            "evidence_class = \"Designed\"",
            "evidence_class = \"Observed\"",
        ),
        NationalGamePolicyError::Evidence,
    );
    for (key, written) in [
        ("hours_cut_bps = 1000", "hours_cut_bps = 0"),
        ("hours_cut_bps = 1000", "hours_cut_bps = 10000"),
        ("floor_hours_bps = 2500", "floor_hours_bps = 0"),
        ("floor_hours_bps = 2500", "floor_hours_bps = 10000"),
        ("cost_cut_bps = 200", "cost_cut_bps = 0"),
        ("cost_cut_bps = 200", "cost_cut_bps = 1000"),
        ("unlock_share_bps = 1000", "unlock_share_bps = 0"),
        ("unlock_share_bps = 1000", "unlock_share_bps = 10001"),
    ] {
        expect_error_on(&table(key, written), refused.clone());
    }
    assert!(
        NationalGamePolicy::parse(&format!("{on}cut = 1\n")).is_err(),
        "an unknown key in the table refuses"
    );
}

/// ADR342: the class hypergraph is one campaign setting, off unless the defines turn it on.
#[test]
fn the_class_hypergraph_setting_is_off_unless_the_defines_turn_it_on() {
    let shipped = NationalGamePolicy::parse(SOURCE).expect("national policy");
    assert!(
        !shipped.class_hypergraph,
        "the shipped world must not seed class hyperedges"
    );
    let on = format!("{SOURCE}\n[class_hypergraph]\nenabled = true\n");
    assert!(
        NationalGamePolicy::parse(&on)
            .expect("the setting parses")
            .class_hypergraph
    );
    let off = format!("{SOURCE}\n[class_hypergraph]\nenabled = false\n");
    assert!(
        !NationalGamePolicy::parse(&off)
            .expect("the setting parses")
            .class_hypergraph
    );
    let unknown = format!("{SOURCE}\n[class_hypergraph]\nenabled = true\nlumpen = true\n");
    assert!(
        NationalGamePolicy::parse(&unknown).is_err(),
        "an unknown key in the setting refuses"
    );
}

#[test]
fn organization_terms_are_designed_bounded_and_absent_from_an_earlier_text() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped policy parses");
    let terms = policy
        .organizer
        .organization
        .as_ref()
        .expect("the shipped policy writes the organization's terms");
    assert_eq!(
        (
            terms.member_assignment_hours,
            terms.struggle_hours_per_item,
            terms.split_threshold,
        ),
        (2, 2, 3)
    );
    let section = SOURCE
        .find("[organizer.organization]")
        .expect("the shipped policy holds the section");
    let earlier = NationalGamePolicy::parse(&SOURCE[..section])
        .expect("a text written before the section still parses");
    assert!(earlier.organizer.organization.is_none());
    let (before, written) = SOURCE.split_at(section);
    for (from, to) in [
        (
            "evidence_class = \"Designed\"",
            "evidence_class = \"Observed\"",
        ),
        ("member_assignment_hours = 2", "member_assignment_hours = 0"),
        ("member_assignment_hours = 2", "member_assignment_hours = 9"),
        ("struggle_hours_per_item = 2", "struggle_hours_per_item = 0"),
        ("struggle_hours_per_item = 2", "struggle_hours_per_item = 9"),
        ("split_threshold = 3", "split_threshold = 0"),
        ("split_threshold = 3", "split_threshold = 3\nunknown = 1"),
    ] {
        let changed = written.replacen(from, to, 1);
        assert_ne!(changed, written, "{from} is written");
        assert!(
            NationalGamePolicy::parse(&format!("{before}{changed}")).is_err(),
            "{to} is refused"
        );
    }
}

/// ADR363 R2 (the Director's ruling of 2026-12-15, "members organize members"): the rebuilt scenario
/// writes two Designed numbers, and a text that writes one without the other is refused.
#[test]
fn members_contact_hours_are_designed_written_together_and_within_the_household_cap() {
    let policy = NationalGamePolicy::parse(TWELVE).expect("the rebuilt scenario parses");
    let terms = policy
        .organizer
        .organization
        .as_ref()
        .expect("the rebuilt scenario writes the organization's terms");
    assert_eq!(
        (terms.member_contact_hours, terms.member_contact_cost_hours),
        (1, 2)
    );
    let earlier = NationalGamePolicy::parse(SOURCE).expect("the shipped policy parses");
    let earlier = earlier.organizer.organization.expect("its terms");
    assert_eq!(
        (
            earlier.member_contact_hours,
            earlier.member_contact_cost_hours
        ),
        (0, 0),
        "a text that writes neither number gives no contact hours"
    );
    for (from, to) in [
        ("member_contact_hours = 1", "member_contact_hours = 0"),
        (
            "member_contact_cost_hours = 2",
            "member_contact_cost_hours = 0",
        ),
        ("member_contact_hours = 1", "member_contact_hours = 9999"),
    ] {
        let changed = TWELVE.replacen(from, to, 1);
        assert_ne!(changed, TWELVE, "{from} is written");
        assert!(
            NationalGamePolicy::parse(&changed).is_err(),
            "{to} is refused"
        );
    }
}

/// R261231: a member household can be asked for up to so many hours a turn, and only where the game says so.
#[test]
fn the_most_hours_of_a_member_household_are_read_from_the_pace_table() {
    let row = |value| {
        format!(
            "[pace.member_hours_most]\nvalue = {value}\nunit = \"hours\"\ntarget = \"a target\"\n\
             reason = \"a reason\"\nrecord = \"a record\"\n"
        )
    };
    let text = |rows: &str| format!("{TWELVE}\n{ABROAD}\n{PACE}\n{rows}");
    let most = |rows: &str| {
        NationalGamePolicy::parse(&text(rows))
            .expect("the row admits")
            .member_hours
            .most
    };
    assert_eq!(most(""), 0, "nobody is asked for others");
    assert_eq!(most(&row(3)), 3);
    for wrong in [0, 673] {
        expect_error_on(&text(&row(wrong)), profile("pace.member_hours_most"));
    }
}

#[test]
fn agitation_terms_are_designed_two_hexes_of_detroit_and_absent_from_an_earlier_text() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped policy parses");
    let terms = policy
        .organizer
        .agitation
        .as_ref()
        .expect("the shipped policy writes agitation's terms");
    // Designed: two real resolution-7 cells on the east side of Detroit, Wayne County, next to each other.
    assert_eq!(
        terms.cells(),
        Some((0x0872_ab2c_45ff_ffff, 0x0872_ab2c_44ff_ffff))
    );
    let (workplace, neighbourhood) = terms.cells().expect("two cells");
    let cell = |raw: u64| H3CellId::try_from(raw).expect("an H3 cell");
    assert_eq!(cell(workplace).resolution(), 7);
    assert!(cell(workplace).is_immediate_neighbour(cell(neighbourhood)));
    assert_eq!(
        terms.agitation_hours, policy.organizer.contact_hours,
        "an act of agitation costs the organizer what a contact costs"
    );
    let section = SOURCE
        .find("[organizer.agitation]")
        .expect("the shipped policy holds the section");
    let earlier = NationalGamePolicy::parse(&SOURCE[..section])
        .expect("a text written before the section still parses");
    assert!(earlier.organizer.agitation.is_none());
    let (before, written) = SOURCE.split_at(section);
    for (from, to) in [
        (
            "evidence_class = \"Designed\"",
            "evidence_class = \"Observed\"",
        ),
        // A resolution-6 cell, a cell that is not one, and the workplace's own cell twice.
        ("\"872ab2c45ffffff\"", "\"862ab2c47ffffff\""),
        ("\"872ab2c45ffffff\"", "\"872ab2c45fffffg\""),
        ("\"872ab2c44ffffff\"", "\"872ab2c45ffffff\""),
        ("agitation_hours = 2", "agitation_hours = 0"),
        ("agitation_hours = 2", "agitation_hours = 9"),
        ("agitation_hours = 2", "agitation_hours = 2\nunknown = 1"),
    ] {
        let changed = written.replacen(from, to, 1);
        assert_ne!(changed, written, "{from} is written");
        assert!(
            NationalGamePolicy::parse(&format!("{before}{changed}")).is_err(),
            "{to} is refused"
        );
    }
}

/// The game's defines as the game captures them: the rebuilt country's defines, its side files and
/// `game.toml`.
fn game_defines() -> String {
    let input = babylon_persistence::economic_catalog::national_game_catalog_input();
    let source = input
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the game's defines");
    std::str::from_utf8(source.bytes())
        .expect("policy text")
        .to_owned()
}

/// The `[county_government]` table of `game.toml`, from its header to the end of its block.
fn county_government_table() -> String {
    const GAME: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../content/scenarios/national-rebuilt/game.toml"
    ));
    let from = GAME
        .find("[county_government]\n")
        .expect("game.toml writes the county's government");
    let block = &GAME[from..];
    let end = block.find("\n\n").map_or(block.len(), |end| end + 1);
    block[..end].to_owned()
}

/// Elections and government design, F.3 step 0: the game captures the Wayne County Commission's
/// Observed terms; a text without the table has no county government, and the feature is off.
#[test]
fn the_county_government_is_off_unless_the_defines_write_it() {
    for shipped in [SOURCE, TWELVE] {
        assert_eq!(
            NationalGamePolicy::parse(shipped)
                .expect("national policy")
                .county_government,
            None,
            "a text without the table has no county government"
        );
    }
    let game = NationalGamePolicy::parse(&game_defines()).expect("the game's policy");
    let government = game
        .county_government
        .expect("the game captures the county's government");
    assert_eq!(government.county.as_str(), "26163");
    assert_eq!(
        Some(government.county),
        game.county_review.as_ref().map(|review| review.county),
        "the body counts the county review's roster"
    );
    assert_eq!(
        government.terms,
        babylon_practice_contract::wayne_county_commission_terms(),
        "15 seats (Charter 3.111), overridden by two thirds (Charter 3.115(5))"
    );
    assert_eq!(
        government.calendar.term_years(),
        4,
        "2021 PA 121, MCL 46.410"
    );
    assert_eq!(government.calendar.last_election_year(), 2024);
    assert_eq!(
        government.filing_fee,
        Currency::from_micro_units(100_000_000),
        "MCL 46.411"
    );
}

/// Design B.7, with the August primary of the owner's ruling: filing closes, the primary, the
/// November count and the seating of the five cycles of a 260-period game.
#[test]
fn the_county_calendar_holds_five_cycles_with_their_primaries() {
    let government = NationalGamePolicy::parse(&game_defines())
        .expect("the game's policy")
        .county_government
        .expect("the county's government");
    let cycles = government
        .calendar
        .cycles_through(babylon_persistence::economic_catalog::NATIONAL_GAME_FINAL_PERIOD)
        .expect("the calendar");
    let periods: Vec<(u16, u64, u64, u64, u64)> = cycles
        .iter()
        .map(|cycle| {
            (
                cycle.election_year,
                cycle.filing_closes,
                cycle.primary,
                cycle.count,
                cycle.seated,
            )
        })
        .collect();
    assert_eq!(
        periods,
        vec![
            (2028, 44, 47, 51, 53),
            (2032, 96, 99, 103, 105),
            (2036, 148, 152, 155, 157),
            (2040, 200, 204, 207, 209),
            (2044, 252, 256, 259, 261),
        ]
    );
}

#[test]
fn the_county_government_table_is_refused_when_wrong() {
    let table = county_government_table();
    let with = |table: &str| format!("{TWELVE}\n{table}");
    assert!(
        NationalGamePolicy::parse(&with(&table)).is_ok(),
        "the table parses on the rebuilt country's defines"
    );
    let county_terms = NationalGamePolicyError::Profile("county government terms".to_owned());
    for (old, new) in [
        ("seats = 15\n", "seats = 0\n"),
        (
            "veto_override_numerator = 2\n",
            "veto_override_numerator = 4\n",
        ),
        ("term_years = 4\n", "term_years = 0\n"),
        ("last_election_year = 2024\n", "last_election_year = 2020\n"),
        ("filing_fee_usd = 100\n", "filing_fee_usd = 0\n"),
        (
            "evidence_class = \"Observed\"\n",
            "evidence_class = \"Designed\"\n",
        ),
    ] {
        expect_error_on(&with(&replace_once(&table, old, new)), county_terms.clone());
    }
    expect_error_on(
        &with(&replace_once(
            &table,
            "county = \"26163\"\n",
            "county = \"26125\"\n",
        )),
        NationalGamePolicyError::Location,
    );
    let source_line = table
        .lines()
        .find(|line| line.starts_with("seats_source = "))
        .expect("the seats name their source")
        .to_owned();
    expect_error_on(
        &with(&replace_once(&table, &source_line, "seats_source = \" \"")),
        county_terms.clone(),
    );
    assert!(
        NationalGamePolicy::parse(&with(&format!("{table}districts = 15\n"))).is_err(),
        "an unknown key refuses"
    );
    expect_error_on(
        &format!("{SOURCE}\n{table}"),
        NationalGamePolicyError::Profile("county_government".to_owned()),
    );
}

/// The keys of `[county_government]` that give the body its parties (design F.3 step 10).
const PARTY_KEYS: [&str; 6] = [
    "parties = ",
    "parties_source = ",
    "opening_lines = ",
    "opening_lines_source = ",
    "qualifying_petition_signatures = ",
    "qualifying_petition_source = ",
];

/// The `[county_government]` table without the lines that start with any of `keys`.
fn without_keys(table: &str, keys: &[&str]) -> String {
    table
        .lines()
        .filter(|line| !keys.iter().any(|key| line.starts_with(key)))
        .flat_map(|line| [line, "\n"])
        .collect()
}

/// Elections and government design, B.9.1, B.9.2 and F.3 step 10: the game reads the Commission's
/// parties, its lines as the game opens, and the qualifying petition's signatures; absent them no
/// seat has a line and no primary is held.
#[test]
fn the_county_government_reads_its_parties_and_lines() {
    let government = NationalGamePolicy::parse(&game_defines())
        .expect("the game's policy")
        .county_government
        .expect("the county's government");
    let parties = government.parties.expect("the game's parties");
    assert_eq!(
        parties.parties(),
        babylon_practice_contract::michigan_parties().as_slice(),
        "MCL 168.532: both parties nominate at the August primary"
    );
    assert_eq!(
        parties.opening_lines(),
        babylon_practice_contract::wayne_county_commission_opening_lines().as_slice(),
        "district 9 on the smaller party's line, the other 14 on the larger party's"
    );
    assert_eq!(
        parties.opening_lines()[8],
        babylon_practice_contract::PartyLine::SmallerParty
    );
    assert_eq!(
        parties.qualifying_petition_signatures(),
        babylon_practice_contract::MICHIGAN_QUALIFYING_PETITION_MINIMUM,
        "MCL 168.544f: the statute's minimum"
    );
    let table = county_government_table();
    let with = |table: &str| format!("{TWELVE}\n{table}");
    let lineless = NationalGamePolicy::parse(&with(&without_keys(&table, &PARTY_KEYS)))
        .expect("a body without parties")
        .county_government
        .expect("the county's government");
    assert_eq!(
        lineless.parties, None,
        "absent the parties no seat has a line and no primary is held"
    );
    assert_eq!(lineless.terms, government.terms);
    assert_eq!(lineless.calendar, government.calendar);
}

#[test]
fn the_county_governments_parties_are_refused_when_wrong() {
    let table = county_government_table();
    let with = |table: &str| format!("{TWELVE}\n{table}");
    let parties_error = NationalGamePolicyError::Profile("county government parties".to_owned());
    for key in PARTY_KEYS {
        expect_error_on(&with(&without_keys(&table, &[key])), parties_error.clone());
    }
    let opening_lines = table
        .lines()
        .find(|line| line.starts_with("opening_lines = "))
        .expect("the table writes the opening's lines")
        .to_owned();
    expect_error_on(
        &with(&replace_once(
            &table,
            &opening_lines,
            &opening_lines.replacen("\"smaller_party\"", "\"green_party\"", 1),
        )),
        NationalGamePolicyError::Profile("county government line".to_owned()),
    );
    expect_error_on(
        &with(&replace_once(
            &table,
            &opening_lines,
            &opening_lines.replacen("\"larger_party\", ", "", 1),
        )),
        parties_error.clone(),
    );
    let parties = table
        .lines()
        .find(|line| line.starts_with("parties = "))
        .expect("the table writes its parties")
        .to_owned();
    expect_error_on(
        &with(&replace_once(
            &table,
            &parties,
            &parties.replacen("smaller_party", "green_party", 1),
        )),
        NationalGamePolicyError::Profile("county government line".to_owned()),
    );
    expect_error_on(
        &with(&replace_once(
            &table,
            &parties,
            &parties.replacen("\"primary\"", "\"lot\"", 1),
        )),
        parties_error.clone(),
    );
    expect_error_on(
        &with(&replace_once(
            &table,
            "qualifying_petition_signatures = 900\n",
            "qualifying_petition_signatures = 0\n",
        )),
        parties_error.clone(),
    );
    let source = table
        .lines()
        .find(|line| line.starts_with("opening_lines_source = "))
        .expect("the lines name their source")
        .to_owned();
    expect_error_on(
        &with(&replace_once(
            &table,
            &source,
            "opening_lines_source = \" \"",
        )),
        parties_error,
    );
}

#[test]
fn the_state_and_federal_forces_are_sourced_and_optional() {
    let policy = NationalGamePolicy::parse(SOURCE).expect("the shipped national policy");
    let state = policy
        .forces
        .state_police
        .expect("the shipped policy authors the state force");
    assert_eq!(state.positions, 3_856, "Observed: the MSP's FY2024-25 FTE");
    assert!(state.positions_source.contains("House Fiscal Agency"));
    assert_eq!(
        (state.detention_hours, state.detention_support_periods),
        (8, Some(1))
    );
    let federal = policy
        .forces
        .federal_force
        .expect("the shipped policy authors the federal force");
    assert_eq!(
        federal.positions, 37_083,
        "the FBI's FY2025 national positions"
    );
    assert!(federal
        .positions_source
        .contains("Federal Bureau of Investigation"));
    assert_eq!(
        (federal.detention_hours, federal.detention_support_periods),
        (8, None),
        "the federal force allows no support"
    );
    // A policy without the tables carries neither force.
    let start = SOURCE
        .find("\n[state_police]\n")
        .expect("the shipped policy holds [state_police]");
    let end = SOURCE
        .find("\n[county_review]\n")
        .expect("the county review follows the forces");
    let without = format!("{}{}", &SOURCE[..start], &SOURCE[end..]);
    let bare = NationalGamePolicy::parse(&without).expect("the forces are optional");
    assert_eq!(bare.forces, national_economy::GameForces::default());
    for changed in [
        SOURCE.replace("positions = 3856", "positions = 0"),
        SOURCE.replace("national_positions = 37083", "national_positions = 0"),
        SOURCE.replace(
            "[state_police]\nevidence_class = \"Observed\"",
            "[state_police]\nevidence_class = \"Designed\"",
        ),
        SOURCE.replace(
            "[federal_force]\nevidence_class = \"Derived\"",
            "[federal_force]\nevidence_class = \"Observed\"",
        ),
        SOURCE.replace(
            "national_positions_source = \"Federal",
            "national_positions_source = \"\"\n# Federal",
        ),
        SOURCE.replace(
            "[federal_force]\n",
            "[federal_force]\ndetention_support_periods = 1\n",
        ),
        SOURCE.replace(
            "[state_police]\n",
            "[state_police]\nnational_positions = 1\nnational_positions_source = \"x\"\n",
        ),
    ] {
        assert_ne!(changed, SOURCE, "the mutation must change the input");
        assert!(NationalGamePolicy::parse(&changed).is_err());
    }
}

/// ADR364 R4: the game's organizer writes the Commission district its neighbourhood votes in, where a
/// canvass and the members' doors land. With the county's government it must be one of the body's
/// seats; the shipped world writes none.
#[test]
fn the_neighbourhoods_district_is_one_of_the_commissions_seats() {
    let district = |text: &str| {
        NationalGamePolicy::parse(text).map(|policy| {
            policy
                .organizer
                .agitation
                .and_then(|terms| terms.neighbourhood_district)
        })
    };
    assert_eq!(district(&game_defines()), Ok(Some(1)));
    assert_eq!(
        district(SOURCE),
        Ok(None),
        "the shipped world writes no district"
    );
    let written = "neighbourhood_district = 1\n";
    for wrong in [
        "neighbourhood_district = 0\n",
        "neighbourhood_district = 16\n",
    ] {
        assert_eq!(
            district(&replace_once(&game_defines(), written, wrong)),
            Err(NationalGamePolicyError::Profile(
                "agitation terms".to_owned()
            )),
            "{wrong}"
        );
    }
    assert_eq!(
        district(&replace_once(&game_defines(), written, "")),
        Ok(None),
        "a game may write no district: its organizer then does not campaign"
    );
}

/// ADR461: an adult's unpaid hours at home are what the surveys find, by place, and a game without the table keeps
/// one figure for every household.
#[test]
fn unpaid_work_at_home_is_what_the_surveys_find_in_each_place() {
    let defines = game_defines();
    let policy = NationalGamePolicy::parse(&defines).expect("the game's policy");
    let work = policy
        .household_time
        .unpaid_work
        .expect("the game's surveys");
    let hours = |region| work.hours_at(EconomicLocation::Foreign(region));
    // 191 minutes a day over 28 days, whole hours.
    assert_eq!(work.at_home, 89);
    // 168 minutes, given by the 59 in 100 who are 15 or older and counted over the 57 in 100 whom the region's own
    // ages have at 16 or older (ADR475).
    assert_eq!(hours(ForeignCounterpart::SubSaharanAfrica), Some(81));
    assert_eq!(hours(ForeignCounterpart::India), Some(91));
    assert_eq!(hours(ForeignCounterpart::Mexico), Some(112));
    for region in ForeignCounterpart::ALL {
        assert!(hours(region).is_some_and(|hours| (60..=112).contains(&hours)));
    }

    let start = defines.find("[unpaid_work]\n").expect("the table");
    let end = start
        + defines[start..]
            .find("\n[value_accounts]")
            .expect("the next table");
    let without = format!("{}{}", &defines[..start], &defines[end..]);
    let policy = NationalGamePolicy::parse(&without).expect("the table is not required");
    assert_eq!(policy.household_time.unpaid_work, None);
}

#[test]
fn unpaid_work_refuses_a_place_twice_or_missing_a_figure_out_of_bounds_and_a_survey_not_named() {
    let defines = game_defines();
    let refused = NationalGamePolicyError::Profile("unpaid_work".to_owned());
    for (old, new) in [
        ("place = \"japan\"\nminutes", "place = \"china\"\nminutes"),
        (
            "place = \"japan\"\nminutes",
            "place = \"atlantis\"\nminutes",
        ),
        ("minutes_per_day = 130\n", "minutes_per_day = 0\n"),
        ("minutes_per_day = 130\n", "minutes_per_day = 1440\n"),
        ("adults_bps = 8880\n", "adults_bps = 10001\n"),
        ("adults_bps = 8880\n", ""),
        (
            "minutes_per_day = 191\n",
            "minutes_per_day = 191\nadults_bps = 8000\n",
        ),
        ("years = \"2021\"", "years = \" \""),
    ] {
        assert_eq!(
            NationalGamePolicy::parse(&replace_once(&defines, old, new)),
            Err(refused.clone()),
            "{old:?} became {new:?}"
        );
    }
}

/// ADR461: every trade that sells says how much of its hours makes value, and public provision, which sells nothing,
/// has no row.
#[test]
fn every_trade_that_sells_says_how_much_of_its_hours_makes_value() {
    let defines = game_defines();
    let policy = NationalGamePolicy::parse(&defines).expect("the game's policy");
    let accounts = policy.value_accounts.expect("the game's accounts");
    assert_eq!(
        accounts.making_bps[&EconomicFunction::BusinessServices],
        7_586
    );
    assert_eq!(
        accounts.making_bps[&EconomicFunction::DistributionTransport],
        10_000
    );
    assert!(!accounts
        .making_bps
        .contains_key(&EconomicFunction::PublicProvisioning));
    let refused = NationalGamePolicyError::Profile("value_accounts".to_owned());
    for (old, new) in [
        (
            "making_bps = { business_services = 7586, ",
            "making_bps = { ",
        ),
        (
            "making_bps = { business_services = 7586, ",
            "making_bps = { business_services = 10001, ",
        ),
        (
            "making_bps = { business_services = 7586, ",
            "making_bps = { public_provisioning = 0, business_services = 7586, ",
        ),
    ] {
        assert_eq!(
            NationalGamePolicy::parse(&replace_once(&defines, old, new)),
            Err(refused.clone()),
            "{old:?} became {new:?}"
        );
    }
}

/// The game's defines, and its `[stocks_by_trade]` table (ADR460) from its header to the end of its block.
fn defines_with_stocks_table() -> (String, String) {
    let defines = game_defines();
    let start = defines
        .find("[stocks_by_trade]\n")
        .expect("the game gives its stocks");
    let end = defines[start..]
        .find("\n\n")
        .expect("another table follows the stocks")
        + 1;
    let table = defines[start..start + end].to_owned();
    (defines, table)
}

/// ADR460: a trade orders up to the period a delivery takes and what it holds at a close, never less than the
/// two periods every trade had, and keeps of its own product what its trade does.
#[test]
fn each_trade_keeps_the_stocks_its_trade_keeps_and_no_less_than_two_periods_of_supplies() {
    let (defines, table) = defines_with_stocks_table();
    let policy = NationalGamePolicy::parse(&defines).expect("the game's policy");
    for trade in TradeSet::Twelve.functions() {
        assert!(
            policy.supplies_target_bps(*trade, "materials") >= 20_000,
            "{trade:?} would run dry in a period when nothing has gone wrong"
        );
    }
    let supplies = |trade| policy.supplies_target_bps(trade, "materials");
    assert_eq!(supplies(EconomicFunction::Food), 20_000);
    assert_eq!(supplies(EconomicFunction::Manufacturing), 23_557);
    assert_eq!(supplies(EconomicFunction::CapitalGoods), 34_079);
    // Copper's own stocks are published, and they stand in place of the trade's: the least a trade may keep.
    assert_eq!(
        policy.supplies_target_bps(EconomicFunction::CapitalGoods, "copper"),
        20_000
    );
    let finished = |trade| policy.finished_stock_bps(trade);
    assert_eq!(finished(EconomicFunction::ConsumerGoods), 4_737);
    assert_eq!(finished(EconomicFunction::Manufacturing), 6_338);
    assert_eq!(policy.shop_target_bps(), 20_000);

    // Without the table every trade keeps what it did: two periods of supplies and one of its product.
    let without = replace_once(&defines, &table, "");
    let policy = NationalGamePolicy::parse(&without).expect("the table is not required");
    assert_eq!(policy.stocks_by_trade, None);
    for trade in TradeSet::Twelve.functions() {
        assert_eq!(policy.supplies_target_bps(*trade, "copper"), 20_000);
        assert_eq!(policy.finished_stock_bps(*trade), 10_000);
    }
}

#[test]
fn the_stocks_by_trade_refuse_a_trade_out_of_place_and_a_figure_out_of_bounds() {
    let (defines, table) = defines_with_stocks_table();
    let refused = NationalGamePolicyError::Profile("stocks_by_trade".to_owned());
    for (old, new) in [
        // Under a period on hand a trade would stop with nothing wrong; over a year is no stock.
        (
            "supplies_bps = { business_services = 20366",
            "supplies_bps = { business_services = 9999",
        ),
        (
            "supplies_bps = { business_services = 20366",
            "supplies_bps = { business_services = 130001",
        ),
        // A trade missing, one that keeps no table of its own, and one no country has.
        (
            "supplies_bps = { business_services = 20366, ",
            "supplies_bps = { ",
        ),
        (
            "supplies_bps = { ",
            "supplies_bps = { distribution_transport = 10000, ",
        ),
        ("supplies_bps = { ", "supplies_bps = { smuggling = 10000, "),
        // Finished goods are for makers of a stored good.
        (
            "finished_bps = { ",
            "finished_bps = { business_services = 10000, ",
        ),
        (
            "finished_bps = { capital_goods = 5764",
            "finished_bps = { capital_goods = 0",
        ),
    ] {
        expect_error_on(&replace_once(&defines, old, new), refused.clone());
    }
    let undated = replace_once(
        &table,
        "evidence_class = \"Derived\"",
        "evidence_class = \"Observed\"",
    );
    expect_error_on(
        &replace_once(&defines, &table, &undated),
        NationalGamePolicyError::Evidence,
    );
    // The older country's defines keep one pace for every trade.
    expect_error_on(&format!("{SOURCE}\n{table}"), refused);
}

/// Growth out of surplus (ADR463): the game writes its four Designed numbers, and a text without the table lets a
/// business grow only where its plan asks. The table is refused with a number out of its bounds, with a key it does
/// not know, without the adjusted economy, or where it does not say that its numbers are Designed.
#[test]
fn growth_out_of_surplus_is_designed_bounded_and_absent_from_an_earlier_text() {
    for shipped in [SOURCE, TWELVE] {
        let policy = NationalGamePolicy::parse(shipped).expect("national policy");
        assert_eq!(policy.growth, None);
    }
    let game = game_defines();
    let terms = NationalGamePolicy::parse(&game)
        .expect("the game's policy")
        .growth
        .expect("the game writes the terms");
    assert_eq!(
        (
            terms.least_yearly_return_bps,
            terms.most_let_go_bps,
            terms.most_added_bps,
            terms.usual_use_bps
        ),
        (1_000, 25, 100, 8_000)
    );
    let start = game.find("[growth_out_of_surplus]\n").expect("the table");
    let end = start + game[start..].find("\n\n").expect("a table follows");
    let table = &game[start..end];
    let with = |from: &str, to: &str| {
        assert_eq!(table.matches(from).count(), 1, "{from}");
        [&game[..start], &table.replace(from, to), &game[end..]].concat()
    };
    for (from, to) in [
        ("most_let_go_bps = 25", "most_let_go_bps = 10001"),
        ("most_added_bps = 100", "most_added_bps = 10001"),
        ("usual_use_bps = 8000", "usual_use_bps = 0"),
        ("usual_use_bps = 8000", "usual_use_bps = 10001"),
        ("usual_use_bps = 8000", "usual_use_bps = 8000\nmore = 1"),
        ("usual_use_bps = 8000", ""),
        ("\"Designed\"", "\"Observed\""),
    ] {
        assert!(
            NationalGamePolicy::parse(&with(from, to)).is_err(),
            "{from} to {to:?}"
        );
    }
    let bounds = with("usual_use_bps = 8000", "usual_use_bps = 10000");
    assert!(NationalGamePolicy::parse(&bounds).is_ok());
    let alone = [SOURCE, "\n\n", table, "\n"].concat();
    assert!(
        NationalGamePolicy::parse(&alone).is_err(),
        "without the adjusted economy"
    );
}

/// What a missing good stops: the game's table, and what each pair it doesn't name keeps.
#[test]
fn a_missing_good_stops_all_half_or_none_of_a_trades_work_as_the_table_says() {
    use babylon_material_circuit::InputStop;
    let policy = NationalGamePolicy::parse(&game_defines()).expect("the game's defines");
    let stops = |trade: EconomicFunction, good: &str| {
        assert!(
            policy.recipes[&trade].inputs.contains_key(good),
            "{trade:?} buys no {good}"
        );
        policy
            .missing_goods
            .get(&(trade, good.to_owned()))
            .copied()
            .unwrap_or(InputStop::All)
    };
    assert_eq!(stops(EconomicFunction::Cars, "lithium"), InputStop::All);
    assert_eq!(stops(EconomicFunction::Steel, "iron_ore"), InputStop::All);
    for trade in [
        EconomicFunction::PublicProvisioning,
        EconomicFunction::HouseholdServices,
    ] {
        assert_eq!(stops(trade, "consumer_goods"), InputStop::Half);
        assert_eq!(stops(trade, "utility"), InputStop::All);
        assert_eq!(stops(trade, "business_services"), InputStop::None);
    }
    assert_eq!(
        stops(EconomicFunction::BusinessServices, "consumer_goods"),
        InputStop::None
    );
    // A pair no row names stops all of the work, as before.
    assert_eq!(
        stops(EconomicFunction::BusinessServices, "food"),
        InputStop::All
    );
}

#[test]
fn a_row_on_missing_goods_names_what_its_trades_buy_once_and_gives_its_source() {
    let defines = game_defines();
    let refused = NationalGamePolicyError::Profile("missing_goods".to_owned());
    let row = |goods: &str, trades: &str, source: &str| {
        format!("{defines}\n[[missing_goods]]\ngoods = [{goods}]\ntrades = [{trades}]\nstops = \"none\"\nours = true\nsource = \"{source}\"\n")
    };
    for (goods, trades, source) in [
        // A pair another row names, a trade nobody has, a good the trade doesn't buy, no good and no source.
        ("\"lithium\"", "\"cars\"", "x"),
        ("\"lithium\"", "", "x"),
        ("\"food\"", "\"smuggling\"", "x"),
        ("\"lithium\"", "\"food\"", "x"),
        ("\"gold\"", "", "x"),
        ("", "\"food\"", "x"),
        ("\"food\"", "\"leisure_hospitality\"", " "),
    ] {
        expect_error_on(&row(goods, trades, source), refused.clone());
    }
    let admitted = row("\"food\"", "\"leisure_hospitality\"", "a test's");
    assert!(NationalGamePolicy::parse(&admitted).is_ok());
}
