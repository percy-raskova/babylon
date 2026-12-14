//! An actor's closed menu (A1): the acts the rules opened and priced.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

use crate::answer::DecisionError;

/// The act every menu carries (ADR329: "every menu has wait").
pub const WAIT_ACT: &str = "wait";

/// One open act: a stable identifier and its description in the game's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub id: String,
    pub description: String,
}

/// A validated, ordered menu. The order is the menu's own; odds are recorded
/// in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActMenu {
    acts: Vec<Act>,
}

impl ActMenu {
    /// Validate a menu: two or more acts, unique lowercase identifiers, and
    /// exactly one [`WAIT_ACT`].
    ///
    /// # Errors
    /// [`DecisionError::Menu`] names the first broken condition.
    pub fn new(acts: Vec<Act>) -> Result<Self, DecisionError> {
        if acts.len() < 2 {
            return Err(DecisionError::Menu("a menu needs at least two acts"));
        }
        let mut seen = BTreeSet::new();
        for act in &acts {
            let well_formed = !act.id.is_empty()
                && act
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if !well_formed {
                return Err(DecisionError::Menu(
                    "an act id must be lowercase ascii, digits or _",
                ));
            }
            if act.description.trim().is_empty() {
                return Err(DecisionError::Menu("an act needs a description"));
            }
            if !seen.insert(act.id.as_str()) {
                return Err(DecisionError::Menu("act ids must be unique"));
            }
        }
        if !seen.contains(WAIT_ACT) {
            return Err(DecisionError::Menu("every menu carries the wait act"));
        }
        Ok(Self { acts })
    }

    /// Borrow the acts in menu order.
    #[must_use]
    pub fn acts(&self) -> &[Act] {
        &self.acts
    }

    /// The one `choice` question asked about a sheet (A3).
    #[must_use]
    pub fn question(&self, instructions: &str) -> Value {
        let mut criteria = Map::new();
        for act in &self.acts {
            criteria.insert(act.id.clone(), Value::String(act.description.clone()));
        }
        json!({"type": "choice", "instructions": instructions, "criteria": criteria})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(id: &str) -> Act {
        Act {
            id: id.to_owned(),
            description: format!("do {id}"),
        }
    }

    #[test]
    fn a_menu_must_carry_wait_and_unique_ids() {
        assert!(ActMenu::new(vec![act("visit_1"), act("wait")]).is_ok());
        assert_eq!(
            ActMenu::new(vec![act("visit_1"), act("visit_2")]),
            Err(DecisionError::Menu("every menu carries the wait act"))
        );
        assert_eq!(
            ActMenu::new(vec![act("wait"), act("wait")]),
            Err(DecisionError::Menu("act ids must be unique"))
        );
        assert_eq!(
            ActMenu::new(vec![act("Visit"), act("wait")]),
            Err(DecisionError::Menu(
                "an act id must be lowercase ascii, digits or _"
            ))
        );
        assert_eq!(
            ActMenu::new(vec![act("wait")]),
            Err(DecisionError::Menu("a menu needs at least two acts"))
        );
    }

    #[test]
    fn the_question_lists_every_act_as_a_criterion() {
        let menu = ActMenu::new(vec![act("visit_1"), act("wait")]).expect("valid menu");
        let q = menu.question("Which act?");
        assert_eq!(q["type"], "choice");
        assert_eq!(q["criteria"]["visit_1"], "do visit_1");
        assert_eq!(q["criteria"]["wait"], "do wait");
    }
}
