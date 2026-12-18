//! The recorded answer (A5, A6): exact masses, the pin, and the digests that
//! tie the masses to the sheet and question they answered.

use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_bsl::probability::Mass;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::menu::ActMenu;

/// How far the model's probabilities may stray from summing to one before
/// the answer is refused. The server returns normalized binary64 values, so
/// anything wider is a malformed answer, not rounding.
const SUM_TOLERANCE: f64 = 1e-6;

/// Every way asking, reading or recording an answer can fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionError {
    /// The menu broke a rule of A1.
    Menu(&'static str),
    /// The loopback request could not be sent or read.
    Transport(String),
    /// The server answered with a status other than 200.
    Status(u16, String),
    /// The answer was not the `choice` shape asked for.
    Answer(String),
    /// A probability could not cross into exact Mass.
    Mass(String),
}

impl Display for DecisionError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Menu(why) => write!(f, "invalid act menu: {why}"),
            Self::Transport(why) => write!(f, "decision server transport: {why}"),
            Self::Status(code, body) => write!(f, "decision server status {code}: {body}"),
            Self::Answer(why) => write!(f, "malformed decision answer: {why}"),
            Self::Mass(why) => write!(f, "odds cannot become Mass: {why}"),
        }
    }
}

impl std::error::Error for DecisionError {}

/// What answered: the exact weights, the exact runtime, and the sheet form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPin {
    /// sha256 of the GGUF weights file.
    pub weights_sha256: String,
    /// The runtime build that read them, e.g. `llama.cpp b13171 88405c1a`.
    pub runtime: String,
    /// The sheet form's version for this actor kind.
    pub form: String,
}

/// One actor's recorded odds for one period: what the tick and replay read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedOdds {
    pub pin: ModelPin,
    /// sha256 of the sheet's canonical JSON bytes.
    pub sheet_sha256: [u8; 32],
    /// sha256 of the question's canonical JSON bytes (the menu as asked).
    pub question_sha256: [u8; 32],
    /// `(act id, Mass nanounits)` in menu order.
    pub masses: Vec<(String, u64)>,
}

impl RecordedOdds {
    /// The masses as Amendment AJ values, in menu order.
    #[must_use]
    pub fn mass_values(&self) -> Vec<Mass> {
        self.masses
            .iter()
            .map(|(_, n)| Mass::from_nanounits(*n))
            .collect()
    }
}

/// sha256 of a JSON value's canonical bytes (`serde_json` writes object keys
/// sorted, as this workspace builds it without `preserve_order`).
///
/// # Errors
/// [`DecisionError::Answer`] if the value cannot be written.
pub(crate) fn json_sha256(value: &Value) -> Result<[u8; 32], DecisionError> {
    let bytes = serde_json::to_vec(value).map_err(|e| DecisionError::Answer(e.to_string()))?;
    Ok(Sha256::digest(&bytes).into())
}

/// Turn one `/v1/systemone` answer into recorded masses.
///
/// The answer's probability keys must be exactly the menu's act ids, each a
/// finite non-negative number, summing to one within [`SUM_TOLERANCE`]. Each
/// crosses into Mass by AJ's one conversion, [`Mass::quantize`].
///
/// # Errors
/// [`DecisionError::Answer`] for a shape or key mismatch, [`DecisionError::Mass`]
/// for a value AJ refuses, or when every mass rounds to zero.
pub fn record_odds(
    pin: ModelPin,
    sheet: &Value,
    question: &Value,
    menu: &ActMenu,
    answer: &Value,
) -> Result<RecordedOdds, DecisionError> {
    let probabilities = answer
        .get("probabilities")
        .and_then(Value::as_object)
        .ok_or_else(|| DecisionError::Answer("no probabilities object".to_owned()))?;
    if probabilities.len() != menu.acts().len() {
        return Err(DecisionError::Answer(format!(
            "{} probabilities for {} acts",
            probabilities.len(),
            menu.acts().len()
        )));
    }
    let mut sum = 0.0_f64;
    let mut masses = Vec::with_capacity(menu.acts().len());
    let mut total: u64 = 0;
    for act in menu.acts() {
        let p = probabilities
            .get(&act.id)
            .and_then(Value::as_f64)
            .ok_or_else(|| DecisionError::Answer(format!("no number for act {}", act.id)))?;
        if !p.is_finite() || p < 0.0 {
            return Err(DecisionError::Answer(format!(
                "act {} has odds {p}",
                act.id
            )));
        }
        sum += p;
        let mass = Mass::quantize(p).map_err(|e| DecisionError::Mass(format!("{e:?}")))?;
        total = total
            .checked_add(mass.nanounits())
            .ok_or_else(|| DecisionError::Mass("total overflows".to_owned()))?;
        masses.push((act.id.clone(), mass.nanounits()));
    }
    if (sum - 1.0).abs() > SUM_TOLERANCE {
        return Err(DecisionError::Answer(format!("odds sum to {sum}")));
    }
    if total == 0 {
        return Err(DecisionError::Mass("every act rounded to zero".to_owned()));
    }
    Ok(RecordedOdds {
        pin,
        sheet_sha256: json_sha256(sheet)?,
        question_sha256: json_sha256(question)?,
        masses,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::menu::Act;

    fn menu() -> ActMenu {
        ActMenu::new(vec![
            Act {
                id: "visit_1".to_owned(),
                description: "Visit one".to_owned(),
            },
            Act {
                id: "wait".to_owned(),
                description: "Make no visit".to_owned(),
            },
        ])
        .expect("valid menu")
    }

    fn pin() -> ModelPin {
        ModelPin {
            weights_sha256: "w".to_owned(),
            runtime: "r".to_owned(),
            form: "f".to_owned(),
        }
    }

    #[test]
    fn odds_become_exact_masses_in_menu_order() {
        let answer = json!({"probabilities": {"wait": 0.25, "visit_1": 0.75}});
        let rec = record_odds(pin(), &json!({"a": 1}), &json!({"q": 1}), &menu(), &answer)
            .expect("well-formed answer records");
        assert_eq!(
            rec.masses,
            vec![
                ("visit_1".to_owned(), 750_000_000),
                ("wait".to_owned(), 250_000_000)
            ]
        );
        assert_eq!(rec.mass_values()[1].nanounits(), 250_000_000);
    }

    #[test]
    fn a_wrong_key_count_or_sum_is_refused() {
        let m = menu();
        let s = json!({});
        let missing = json!({"probabilities": {"visit_1": 1.0}});
        assert!(matches!(
            record_odds(pin(), &s, &s, &m, &missing),
            Err(DecisionError::Answer(_))
        ));
        let stranger = json!({"probabilities": {"visit_1": 0.5, "raid": 0.5}});
        assert!(matches!(
            record_odds(pin(), &s, &s, &m, &stranger),
            Err(DecisionError::Answer(_))
        ));
        let short = json!({"probabilities": {"visit_1": 0.5, "wait": 0.4}});
        assert!(matches!(
            record_odds(pin(), &s, &s, &m, &short),
            Err(DecisionError::Answer(_))
        ));
        let negative = json!({"probabilities": {"visit_1": 1.5, "wait": -0.5}});
        assert!(matches!(
            record_odds(pin(), &s, &s, &m, &negative),
            Err(DecisionError::Answer(_))
        ));
    }

    #[test]
    fn the_sheet_digest_ignores_key_order_but_not_content() {
        let a = json_sha256(&json!({"x": 1, "y": 2})).expect("digest");
        let b = json_sha256(&serde_json::from_str::<Value>(r#"{"y":2,"x":1}"#).expect("json"))
            .expect("digest");
        let c = json_sha256(&json!({"x": 1, "y": 3})).expect("digest");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
