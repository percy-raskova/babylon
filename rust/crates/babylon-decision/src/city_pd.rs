//! City PD's sheet (A2) and menu (A1): what the department may know, in the
//! game's words, and the open cases it can afford to visit. The department
//! sees only its own books and its own file; never the player's plans.

use serde_json::{json, Value};

use crate::answer::DecisionError;
use crate::menu::{Act, ActMenu, WAIT_ACT};

/// The sheet form's version; a change is a new pin (A9: shown to the
/// Director before it ships).
pub const CITY_PD_FORM_VERSION: &str = "city-pd-sheet/v3";

/// The question asked of every City PD sheet. "Best serves what it pursues,
/// for what it costs" is the design's own wording (A3, A7), and the probe of
/// 2026-12-14 found it gives sharper, state-following odds than "will take".
pub const CITY_PD_INSTRUCTIONS: &str =
    "Which one of these acts best serves what this police department pursues, for what it costs?";

/// City PD's stated aim (A2), in the game's words. The aim carries the reason a visit is worth
/// making: measured 2026-12-14, a sheet whose aim said only "its appropriation" gave the
/// active, never-visited case 13% and wait 37%; this aim gave it 82%.
pub const CITY_PD_AIM: &str = "the city's appropriation for public-order observation, which the council renews in proportion to the active organizing it can show it has on file; a visit that finds nothing new adds nothing to the file";

const MICROS_PER_DOLLAR: i128 = 1_000_000;

/// One open case, as City PD's own file holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityPdCaseView {
    /// The visit's act id, as the engine names it
    /// (`babylon_practice_contract::city_pd_visit_act`).
    pub act_id: String,
    /// The workplace as the public record names it.
    pub workplace: String,
    pub contacts_seen: u32,
    pub contacts_last_two_periods: u32,
    pub periods_since_last_contact: u64,
    /// `None` when never visited.
    pub periods_since_last_visit: Option<u64>,
    /// A visit to this case is already set for the coming period.
    pub visit_pending: bool,
}

impl CityPdCaseView {
    /// The game states the arithmetic in words; the model only weighs it.
    /// Measured 2026-12-14 on 40 seeded situations: raw counts gave odds no
    /// better than chance at the active case (44% against 43%); these words
    /// gave 60%, and halved the odds on a stale case (21% to 10%).
    fn activity(&self) -> String {
        match self.contacts_last_two_periods {
            0 => format!(
                "organizing there has gone quiet: no public contact for {} periods",
                self.periods_since_last_contact
            ),
            1 => {
                "organizing there continues: one public contact in the last two periods".to_owned()
            }
            _ => "organizing there is active now: several public contacts in the last two periods"
                .to_owned(),
        }
    }

    fn file(&self) -> &'static str {
        if self.visit_pending {
            return "we already visit it this coming period; a further visit would add only what that visit leaves";
        }
        match self.periods_since_last_visit {
            None => "we have never visited; anything we see there would be new to our file",
            Some(v) if v <= self.periods_since_last_contact => {
                "we visited after the latest contact we know of; a visit now would likely find nothing new"
            }
            Some(_) => "there has been public contact since our last visit; a visit could add to our file",
        }
    }
}

/// City PD's sheet for one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityPdSheet {
    pub city: String,
    pub aim: String,
    pub period: u64,
    pub money_micros: i128,
    pub visit_cost_micros: i128,
    pub cases: Vec<CityPdCaseView>,
}

impl CityPdSheet {
    /// The sheet as the state the model reads.
    #[must_use]
    pub fn state(&self) -> Value {
        let cases: Vec<Value> = self
            .cases
            .iter()
            .map(|c| {
                json!({
                    "case": c.act_id,
                    "workplace": c.workplace,
                    "activity": c.activity(),
                    "our file": c.file(),
                    "public organizing contacts on file": c.contacts_seen,
                })
            })
            .collect();
        json!({
            "actor": format!("the City Police Department, {}", self.city),
            "what it pursues": self.aim,
            "period": self.period,
            "its books": {
                "money it can spend this period": self.money_micros / MICROS_PER_DOLLAR,
                "cost of one observation visit": self.visit_cost_micros / MICROS_PER_DOLLAR,
            },
            "its open cases": cases,
        })
    }

    /// The menu (A1): a visit to each open case it can afford, and wait.
    /// When it cannot afford a visit the menu is wait alone, so no model is
    /// asked: `None`.
    ///
    /// # Errors
    /// [`DecisionError::Menu`] if two cases share a workplace.
    pub fn menu(&self) -> Result<Option<ActMenu>, DecisionError> {
        if self.cases.is_empty() || self.money_micros < self.visit_cost_micros {
            return Ok(None);
        }
        let dollars = self.visit_cost_micros / MICROS_PER_DOLLAR;
        let mut acts: Vec<Act> = self
            .cases
            .iter()
            .map(|c| Act {
                id: c.act_id.clone(),
                description: format!("Visit the case at {} (cost {dollars})", c.workplace),
            })
            .collect();
        acts.push(Act {
            id: WAIT_ACT.to_owned(),
            description: "Make no visit this period".to_owned(),
        });
        ActMenu::new(acts).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(money: i128) -> CityPdSheet {
        CityPdSheet {
            city: "Detroit, Wayne County, Michigan".to_owned(),
            aim: "its appropriation".to_owned(),
            period: 9,
            money_micros: money,
            visit_cost_micros: 900 * MICROS_PER_DOLLAR,
            cases: vec![CityPdCaseView {
                act_id: "visit_07".to_owned(),
                workplace: "a hospital in Midtown".to_owned(),
                contacts_seen: 3,
                contacts_last_two_periods: 2,
                periods_since_last_contact: 0,
                periods_since_last_visit: None,
                visit_pending: false,
            }],
        }
    }

    #[test]
    fn an_unaffordable_visit_leaves_no_question() {
        assert_eq!(sheet(100 * MICROS_PER_DOLLAR).menu(), Ok(None));
    }

    #[test]
    fn the_menu_is_each_case_and_wait() {
        let menu = sheet(4_000 * MICROS_PER_DOLLAR)
            .menu()
            .expect("valid")
            .expect("affordable");
        let ids: Vec<&str> = menu.acts().iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["visit_07", "wait"]);
    }

    #[test]
    fn the_state_holds_only_the_departments_own_file() {
        let state = sheet(4_000 * MICROS_PER_DOLLAR).state();
        assert_eq!(state["its books"]["money it can spend this period"], 4_000);
        assert_eq!(
            state["its open cases"][0]["our file"],
            "we have never visited; anything we see there would be new to our file"
        );
        assert!(state["its open cases"][0]["activity"]
            .as_str()
            .expect("activity is text")
            .starts_with("organizing there is active now"));
    }

    #[test]
    fn a_visit_after_the_last_contact_is_stated_as_stale() {
        let mut case = sheet(0).cases[0].clone();
        case.periods_since_last_contact = 3;
        case.periods_since_last_visit = Some(1);
        assert!(case
            .file()
            .starts_with("we visited after the latest contact"));
        case.periods_since_last_visit = Some(5);
        assert!(case
            .file()
            .starts_with("there has been public contact since"));
    }
}
