//! The rule pack's admission over the shipped national rules and declarations.
use super::preset::{self, ClassTheory, NationalGraph};
use super::rule_pack::{self, RulePackReason, RulePackRefusal};
use crate::economic_catalog::SourceArtifactKind;
use crate::national_economy::NationalGamePolicy;

/// A mechanic a modder adds: each organization records the period it last saw.
pub(crate) const MOD_RULE: &str = r#"(rule mod-test/organization-period
  :role mechanic
  :evidence designed
  :material-basis "A test mod: each organization records the last period it saw."
  :fuel 512
  (anchor :after ooda)
  (bindings
    (binding current-period :tick)
    (binding county :field organization/county-fips))
  (effects
    (update-node self organization/county-fips (set current-period))))
"#;

/// A mod that sums over every place's land and wears one.
const MOD_LAND_RULE: &str = r#"(rule mod-test/dust
  :role mechanic
  :evidence designed
  :material-basis "A test mod: where the whole world farms, the wind takes half of a place's soil."
  :fuel 8192
  (anchor :after metabolism)
  (bindings
    (binding soil :field land/soil)
    (binding farmed :expr (fold sum (nodes NodeType/LAND) (field-of it land/batches))))
  (when (> farmed 0))
  (effects
    (update-node self land/soil (set (floor (/ (- soil 0c) 2))))))
"#;

/// A mechanic a modder adds over the regions abroad: after period 1 Mexico sends nothing and China a quarter.
const MOD_REGION_RULE: &str = r#"(rule mod-test/shut-two
  :role mechanic
  :evidence designed
  :material-basis "A test mod: from period 2 China sends the country a quarter and Mexico nothing."
  :fuel 128
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding shipped :field region/shipped-grams)
    (binding code :field region/code))
  (when (and (= period 1) (or (= code 2) (= code 3))))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set (if (= code 3) (floor (/ (* shipped 2500) 10000)) 0)))))
"#;

fn shipped() -> Vec<u8> {
    preset::national_county_review_rules(NationalGraph::Companies, ClassTheory::Left)
}

fn with(added: &str) -> Vec<u8> {
    let mut pack = shipped();
    pack.extend_from_slice(b"\n; mod test.bsl\n");
    pack.extend_from_slice(added.as_bytes());
    pack
}

fn check(pack: &[u8]) -> Result<(), RulePackRefusal> {
    let declarations = preset::company_structure(None);
    let declarations = std::str::from_utf8(&declarations).expect("the declarations are text");
    rule_pack::admit(pack, &shipped(), declarations, None)
}

#[test]
fn the_shipped_rules_alone_are_admitted() {
    check(&shipped()).expect("the shipped pack");
}

#[test]
fn an_added_rule_that_passes_the_checker_is_admitted() {
    check(&with(MOD_RULE)).expect("a governed added mechanic");
}

#[test]
fn a_changed_shipped_rule_is_refused() {
    let pack = String::from_utf8(shipped())
        .expect("text")
        .replacen(
            ":fuel 1000000\n  (anchor :after metabolism)",
            ":fuel 999\n  (anchor :after metabolism)",
            1,
        )
        .into_bytes();
    assert_ne!(pack, shipped(), "the fixture changes the material period");
    let refusal = check(&pack).expect_err("a changed shipped rule");
    assert_eq!(refusal.reason, RulePackReason::ShippedRule);
    assert_eq!(refusal.rule_id.as_deref(), Some("material/period"));
}

#[test]
fn an_absent_shipped_rule_is_refused() {
    let text = String::from_utf8(shipped()).expect("text");
    let start = text
        .find("(rule company/portfolio-investment")
        .expect("the portfolio rule");
    let end = text
        .find("(rule organizer/organizer-products")
        .expect("the organizer rule");
    let pack = format!("{}{}", &text[..start], &text[end..]);
    let refusal = check(pack.as_bytes()).expect_err("an absent shipped rule");
    assert_eq!(refusal.reason, RulePackReason::ShippedRule);
    assert_eq!(
        refusal.rule_id.as_deref(),
        Some("company/portfolio-investment")
    );
}

#[test]
fn an_added_native_operation_is_refused() {
    let refusal = check(&with(
        r#"(rule mod-test/second-period
  :role mechanic
  :evidence designed
  :material-basis "A second material close."
  :fuel 1000000
  (anchor :after metabolism)
  (material-cycle))
"#,
    ))
    .expect_err("a second native close");
    assert_eq!(refusal.reason, RulePackReason::NativeOperation);
    assert_eq!(refusal.rule_id.as_deref(), Some("mod-test/second-period"));
}

#[test]
fn an_added_rule_with_an_ungoverned_effect_is_refused() {
    let intent = MOD_RULE.replacen(":role mechanic", ":role intent", 1);
    let refusal = check(&with(&intent)).expect_err("an intent with no allowance row");
    assert_eq!(refusal.reason, RulePackReason::Checker);
    assert_eq!(
        refusal.rule_id.as_deref(),
        Some("mod-test/organization-period")
    );
    assert!(
        refusal.to_string().contains("mod-test/organization-period"),
        "{refusal}"
    );
}

#[test]
fn an_added_rule_the_checker_refuses_is_refused() {
    let undeclared = MOD_RULE.replace("organization/county-fips", "organization/no-such-field");
    let refusal = check(&with(&undeclared)).expect_err("an undeclared field");
    assert_eq!(refusal.reason, RulePackReason::Checker);
    assert_eq!(
        refusal.rule_id.as_deref(),
        Some("mod-test/organization-period")
    );
}

#[test]
fn an_added_rule_may_not_take_a_shipped_id() {
    let taken = MOD_RULE.replace("mod-test/organization-period", "material/period");
    let refusal = check(&with(&taken)).expect_err("a duplicate rule id");
    assert_eq!(refusal.reason, RulePackReason::Checker);
    let duplicate = babylon_bsl::rule_pipeline::LoadError::DuplicateRuleId {
        rule_id: "material/period".to_owned(),
    };
    assert_eq!(refusal.code, duplicate.spec_code());
    assert!(refusal.code.is_some());
}

#[test]
fn an_added_intrinsic_is_refused() {
    let refusal = check(&with(
        "(intrinsic mod-test/double (x real) :returns real :cost 1)\n",
    ))
    .expect_err("an intrinsic");
    assert_eq!(refusal.reason, RulePackReason::Intrinsic);
}

/// The game's roster: the class theory with the regions abroad, the soil, the homes, the nations and the prisons.
const GAME: ClassTheory = ClassTheory::Included {
    abroad: true,
    land: true,
    homes: true,
    nations: true,
    street: true,
    prisons: true,
};

/// The game's defines, as the game captures them.
fn game_policy() -> NationalGamePolicy {
    preset::national_game_catalog_input()
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .and_then(|source| NationalGamePolicy::from_captured_bytes(source.bytes()).ok())
        .expect("the game's defines")
}

/// The declarations the game's rules are checked against: the classes', and the fields that its defines ask for.
fn game_declarations() -> String {
    String::from_utf8(preset::company_structure(Some(&game_policy())))
        .expect("the declarations are text")
}

/// The class theory brings a rule that declares `floor` (ADR392): a mod is still admitted beside it, and an
/// intrinsic of its own is still refused.
#[test]
fn a_mod_is_admitted_beside_a_shipped_intrinsic() {
    let shipped = preset::national_county_review_rules(NationalGraph::Companies, GAME);
    assert!(std::str::from_utf8(&shipped)
        .expect("the shipped rules are text")
        .contains("(intrinsic "));
    let declarations = game_declarations();
    let check = |added: &str| {
        let mut pack = shipped.clone();
        pack.push(b'\n');
        pack.extend_from_slice(added.as_bytes());
        rule_pack::admit(&pack, &shipped, &declarations, None)
    };
    check(MOD_RULE).expect("a mod rule beside a shipped intrinsic");
    let refusal = check("(intrinsic mod-test/double (x real) :returns real :cost 1)\n")
        .expect_err("an intrinsic of the mod's own");
    assert_eq!(refusal.reason, RulePackReason::Intrinsic);
}

#[test]
fn a_mod_may_change_what_a_region_abroad_keeps() {
    // The shipped rules sum over the regions abroad (ADR392), so the check has to know how many can stand.
    let shipped = preset::national_county_review_rules(NationalGraph::Companies, GAME);
    let declarations = game_declarations();
    let mut pack = shipped.clone();
    pack.push(b'\n');
    pack.extend_from_slice(MOD_REGION_RULE.as_bytes());
    rule_pack::admit(&pack, &shipped, &declarations, None).expect("a mod over the regions abroad");
}

/// A mechanic a modder adds over the prisons: an officer holds six people by force, not four.
const MOD_PRISON_RULE: &str = r#"(rule mod-test/armed-officers
  :role mechanic
  :evidence designed
  :material-basis "A test mod: an officer holds six people by force."
  :fuel 64
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding held :field prison/held))
  (when (and (= period 1) (> held 0)))
  (effects (update-node self prison/control-capacity (set 6))))
"#;

/// The game's captured rules hold the class theory and the prisons, and a world without a prison the class theory alone.
#[test]
fn the_game_keeps_its_class_theory_beside_its_prisons() {
    let holds = |pack: &[u8], rule: &str| {
        std::str::from_utf8(pack)
            .expect("the rules are text")
            .contains(&format!("(rule {rule}\n"))
    };
    let theory = "economics/class-fundamental-theorem";
    let prisons = "control-ratio/prison-p1-doors";
    let rules = |classes| preset::national_material_rules(NationalGraph::Companies, classes);
    let access = "imperial-rent/abroad-p2-movement";
    for (abroad, held) in [(true, true), (true, false), (false, true), (false, false)] {
        let pack = rules(ClassTheory::Included {
            abroad,
            land: abroad,
            homes: true,
            nations: true,
            street: true,
            prisons: held,
        });
        assert!(holds(&pack, theory));
        assert_eq!(holds(&pack, access), abroad);
        assert_eq!(holds(&pack, prisons), held);
        let text = std::str::from_utf8(&pack).expect("the rules are text");
        assert_eq!(
            text.matches("\n(intrinsic floor ").count(),
            usize::from(abroad || held),
            "a roster declares `floor` once"
        );
    }
    let none = rules(ClassTheory::Left);
    assert!(!holds(&none, theory) && !holds(&none, prisons));
}

#[test]
fn a_mod_may_change_the_prisons_of_the_game() {
    let shipped = preset::national_county_review_rules(NationalGraph::Companies, GAME);
    let declarations = game_declarations();
    let mut pack = shipped.clone();
    pack.push(b'\n');
    pack.extend_from_slice(MOD_PRISON_RULE.as_bytes());
    rule_pack::admit(&pack, &shipped, &declarations, None).expect("a mod over the prisons");
    let prisons = game_policy().prisons.expect("the game's prisons");
    assert_eq!(prisons.places.len(), rule_pack::PRISONS);
}

#[test]
fn a_mod_may_change_the_soil_of_a_place() {
    let shipped = preset::national_county_review_rules(NationalGraph::Companies, GAME);
    let declarations = game_declarations();
    let mut pack = shipped.clone();
    pack.push(b'\n');
    pack.extend_from_slice(MOD_LAND_RULE.as_bytes());
    rule_pack::admit(&pack, &shipped, &declarations, None).expect("a mod over the places' land");
}

#[test]
fn a_pack_that_is_not_text_is_refused() {
    let mut pack = shipped();
    pack.extend_from_slice(&[0xff, 0xfe]);
    let refusal = check(&pack).expect_err("not UTF-8");
    assert_eq!(refusal.reason, RulePackReason::NotUtf8);
}
