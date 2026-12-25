//! The national rule pack: the shipped rules a campaign's sections require, then any rule a
//! modder added. Admission checks the pack each time a catalog is captured or reopened.

use babylon_bsl::causal_contract::{self, EffectSignature};
use babylon_bsl::rule_pipeline;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_tick::farmland::{ABROAD, CARIBBEAN};
use babylon_tick::{ContentRuleSource, PrepareError};
use std::borrow::Cow;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::fmt::Write as _;

/// Why a captured rule pack is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulePackReason {
    /// The pack is not UTF-8.
    NotUtf8,
    /// A shipped rule the campaign's sections require is absent or changed.
    ShippedRule,
    /// An added rule invokes one of the engine's native operations, which only shipped rules
    /// schedule.
    NativeOperation,
    /// The pack declares an intrinsic; a mod adds rules only.
    Intrinsic,
    /// The BSL checker or the governance tables refused the pack.
    Checker,
}

/// A refused rule pack: why, which rule and, when the capture knows it, which mod file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulePackRefusal {
    pub reason: RulePackReason,
    pub rule_id: Option<String>,
    /// The spec code of a checker refusal, where the failing stage names one.
    pub code: Option<&'static str>,
    pub mod_file: Option<String>,
    pub detail: String,
}

impl std::fmt::Display for RulePackRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let reason = match self.reason {
            RulePackReason::NotUtf8 => "the rule pack is not UTF-8",
            RulePackReason::ShippedRule => "a shipped rule is absent or changed",
            RulePackReason::NativeOperation => {
                "an added rule invokes a native operation, which only shipped rules schedule"
            }
            RulePackReason::Intrinsic => "the rule pack declares an intrinsic; mods add rules only",
            RulePackReason::Checker => "the BSL checker refused an added rule",
        };
        write!(f, "{reason}")?;
        if let Some(rule_id) = &self.rule_id {
            write!(f, ": rule {rule_id}")?;
        }
        if let Some(file) = &self.mod_file {
            write!(f, " in mod file {file}")?;
        }
        if let Some(code) = self.code {
            write!(f, " ({code})")?;
        }
        if !self.detail.is_empty() {
            write!(f, ": {}", self.detail)?;
        }
        Ok(())
    }
}

impl std::error::Error for RulePackRefusal {}

fn refusal(reason: RulePackReason, rule_id: Option<String>, detail: String) -> RulePackRefusal {
    RulePackRefusal {
        reason,
        rule_id,
        code: None,
        mod_file: None,
        detail,
    }
}

fn checker(error: &PrepareError) -> RulePackRefusal {
    let (rule_id, code) = match error {
        PrepareError::Rule { rule_id, error } => (rule_id.clone(), error.spec_code()),
        PrepareError::Probability { rule_id, .. } => (rule_id.clone(), None),
        _ => (None, None),
    };
    RulePackRefusal {
        code,
        ..refusal(RulePackReason::Checker, rule_id, error.to_string())
    }
}

/// Whether an effect is one of the engine's native operations.
const fn is_native(effect: &EffectSignature) -> bool {
    matches!(
        effect,
        EffectSignature::MaterialCycle
            | EffectSignature::OrganizerProducts
            | EffectSignature::OrganizerPractice
            | EffectSignature::CityPdObserve
            | EffectSignature::CountyReview
    )
}

/// The declarations with the regions abroad and the places' farmland standing on them, where they declare those. The
/// check reads how many nodes a query can meet from the world's own nodes, and bare declarations have none; a world
/// with regions has one for each (ADR392) and one for each place's land (ADR440), and a rule may sum over them.
fn with_regions(declarations: &str) -> Cow<'_, str> {
    let mut names = Vec::new();
    if declarations.contains("(deffield region/code ") {
        names.extend(ForeignCounterpart::ALL.map(|region| {
            let name = region.as_str().replace('_', "-");
            format!("\n  (node {name} NodeType/REGION)")
        }));
    }
    if declarations.contains("(deffield land/code ") {
        // The state codes, the Caribbean's among them, and the regions'.
        let abroad = (1..=ForeignCounterpart::ALL.len() as u64).map(|region| ABROAD + region);
        let codes = (1..=CARIBBEAN).chain(abroad);
        names.extend(codes.map(|code| format!("\n  (node land-{code} NodeType/LAND)")));
    }
    let nodes = names.concat();
    match declarations.trim_end().strip_suffix(')') {
        Some(open) if !nodes.is_empty() => Cow::Owned(format!("{open}{nodes})")),
        _ => Cow::Borrowed(declarations),
    }
}

/// The jails and prisons of the game (`prisons.toml`): a mod's rules are checked against as many.
pub(super) const PRISONS: usize = 27;

/// The declarations with the prisons standing on them, where they declare any. The check reads how many nodes a query
/// can meet from the world's own nodes, and bare declarations have none; the prisons' rules sum over them (ADR450).
fn with_prisons(declarations: &str) -> Cow<'_, str> {
    let Some(open) = declarations
        .contains("(deffield prison/code ")
        .then(|| declarations.trim_end().strip_suffix(')'))
        .flatten()
    else {
        return Cow::Borrowed(declarations);
    };
    let mut nodes = String::new();
    for code in 1..=PRISONS {
        let _ = write!(nodes, "\n  (node prison-{code} NodeType/PRISON)");
    }
    Cow::Owned(format!("{open}{nodes})"))
}

/// Admit a national rule pack against the shipped rules its sections require: each shipped rule is
/// present and unchanged, the pack declares the shipped intrinsics and no other, no added rule
/// invokes a native operation, and the whole pack passes the BSL checker and the governance tables
/// against the campaign's declarations, the same preparation the live tick runs.
///
/// # Errors
/// A [`RulePackRefusal`] naming the first refused rule.
pub(super) fn admit(
    pack: &[u8],
    shipped: &[u8],
    declarations: &str,
    prelude: Option<&str>,
) -> Result<(), RulePackRefusal> {
    // The shipped composition is admitted by construction: no added rule, nothing to check.
    if pack == shipped {
        return Ok(());
    }
    let text = std::str::from_utf8(pack)
        .map_err(|_| refusal(RulePackReason::NotUtf8, None, String::new()))?;
    let shipped = std::str::from_utf8(shipped)
        .map_err(|_| refusal(RulePackReason::NotUtf8, None, "shipped rules".to_owned()))?;
    let (intrinsics, rules) = rule_pipeline::split_content(text).map_err(|error| {
        checker(&PrepareError::Rule {
            rule_id: None,
            error,
        })
    })?;
    let (shipped_intrinsics, required) = rule_pipeline::split_content(shipped)
        .map_err(|error| refusal(RulePackReason::ShippedRule, None, error.to_string()))?;
    if intrinsics != shipped_intrinsics {
        return Err(refusal(RulePackReason::Intrinsic, None, String::new()));
    }
    for rule in &required {
        if !rules
            .iter()
            .any(|captured| captured.rule_id == rule.rule_id && captured.form == rule.form)
        {
            return Err(refusal(
                RulePackReason::ShippedRule,
                Some(rule.rule_id.clone()),
                String::new(),
            ));
        }
    }
    for added in rules.iter().filter(|rule| {
        !required
            .iter()
            .any(|shipped| shipped.rule_id == rule.rule_id)
    }) {
        let effects = causal_contract::effect_footprint(&added.form).map_err(|error| {
            refusal(
                RulePackReason::Checker,
                Some(added.rule_id.clone()),
                error.to_string(),
            )
        })?;
        if effects.iter().any(is_native) {
            return Err(refusal(
                RulePackReason::NativeOperation,
                Some(added.rule_id.clone()),
                String::new(),
            ));
        }
    }
    let preludes = prelude
        .map(|source| ContentRuleSource {
            source_id: "prelude",
            source,
        })
        .into_iter()
        .collect::<Vec<_>>();
    babylon_tick::analyze_content_set_sources(
        ContentRuleSource {
            source_id: "declarations",
            source: &with_prisons(&with_regions(declarations)),
        },
        &preludes,
        &[ContentRuleSource {
            source_id: "rules",
            source: text,
        }],
    )
    .map(drop)
    .map_err(|error| checker(&error))
}
