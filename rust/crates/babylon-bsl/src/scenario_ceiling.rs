//! The room a scenario declares for types of tie its rules may make, and the ceilings every static
//! bound is computed against (§3.7, D230, ADR501).
//!
//! ```text
//! (ceiling <EdgeType/MEMBER> :ceiling <n>)
//! (ceiling <HyperedgeType/MEMBER> :ceiling <n> :max-members <m>)
//! ```

#![allow(
    clippy::result_large_err,
    reason = "the scenario loader's error carries the full authored refusal context"
)]

use crate::fuel::CardinalityCeilings;
use crate::manifest::{self, CeilingRow};
use crate::reader::SExpr;
use crate::scenario::{self, LoadedScenario, ScenarioError};
use crate::vocabulary::{ClosedVocabulary, EnumKind};
use std::collections::{BTreeMap, HashMap};

impl LoadedScenario {
    /// How many of each element there can be, for the static bound (§3.7): the room declared for a
    /// type of tie a rule may make, and for every other type the count the scenario built.
    ///
    /// # Errors
    ///
    /// `E-LOAD-041` when the scenario already holds more of a type, or a longer member list, than
    /// it declares room for.
    pub fn cardinality_ceilings(&self) -> Result<CardinalityCeilings, ScenarioError> {
        let counted = |kind: &str, counts: &HashMap<String, u64>| -> Vec<(String, u64)> {
            counts
                .iter()
                .map(|(member, count)| (format!("{kind}/{member}"), *count))
                .collect()
        };
        let mut ceilings: HashMap<String, u64> = counted("NodeType", &self.node_types)
            .into_iter()
            .chain(counted("EdgeType", &self.edge_types))
            .chain(counted("HyperedgeType", &self.hyperedge_types))
            .collect();
        let mut max_members: HashMap<String, u64> =
            counted("HyperedgeType", &self.max_members_seen)
                .into_iter()
                .collect();
        for (key, row) in &self.declared_ceilings {
            let built = ceilings.get(key).copied().unwrap_or(0);
            if built > row.ceiling {
                return Err(over_ceiling(key, "holds", built, "of it", row.ceiling));
            }
            ceilings.insert(key.clone(), row.ceiling);
            if let Some(most) = row.max_members {
                let longest = max_members.get(key).copied().unwrap_or(0);
                if longest > most {
                    return Err(over_ceiling(key, "lists", longest, "members in one", most));
                }
                max_members.insert(key.clone(), most);
            }
        }
        Ok(CardinalityCeilings::new(ceilings, max_members))
    }
}

fn over_ceiling(key: &str, verb: &str, built: u64, what: &str, room: u64) -> ScenarioError {
    scenario::coded_err(
        "E-LOAD-041",
        format!("the scenario {verb} {built} {what} {key}, over the {room} it declares (§3.7)"),
    )
}

/// `(ceiling <EdgeType/MEMBER> :ceiling <n>)` or
/// `(ceiling <HyperedgeType/MEMBER> :ceiling <n> :max-members <m>)`: room for a tie a rule may make.
/// The row is the manifest's (§2.9), read by its own parser. A `NodeType` row is refused because no
/// rule makes an element, and `:invariant` because nothing here would hold a rule to it.
pub(crate) fn load_ceiling(
    form: &SExpr,
    declared: &mut BTreeMap<String, CeilingRow>,
    vocabulary: Option<&ClosedVocabulary>,
) -> Result<(), ScenarioError> {
    let (key, row) = manifest::parse_ceiling_row(form).map_err(|error| ScenarioError {
        code: error.spec_code(),
        identity: None,
        message: format!("ceiling: {error}"),
        position: None,
    })?;
    if row.invariant || row.kind == EnumKind::NodeType {
        return Err(scenario::err(format!(
            "ceiling {key}: a scenario declares room only for ties, an EdgeType or a \
             HyperedgeType, and without :invariant"
        )));
    }
    if let (Some(vocabulary), Some((enum_type, member))) = (vocabulary, key.split_once('/')) {
        vocabulary
            .check_enum_ref(enum_type, member)
            .map_err(|error| scenario::vocab_err(format!("ceiling {key}"), &error))?;
    }
    if declared.insert(key.clone(), row).is_some() {
        return Err(scenario::err(format!("ceiling {key} is declared twice")));
    }
    Ok(())
}
