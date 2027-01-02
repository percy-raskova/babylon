//! Stoppage call: what the organization asked, where, and whether it can hold out.
//!
//! One card over the organizer view the client holds, which the page carries in its request
//! (ADR354). It shows the same record in both views: the call, the ask, the pay of the
//! organization's own households, the fund behind the call and the forecast of the call. A
//! figure the view does not carry is stated as not known, with what is missing, and is never
//! shown as zero.

use crate::human_numbers;
use crate::tooltip;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{
    CardKindId, CardOutcome, CardRequest, CardSpec, OrganizerKnowledge, StoppageFacts,
    StoppageForecast,
};
use babylon_persistence::ArchiveSubjectKind;
use babylon_practice_contract::OrganizerStrikeFund;

use super::access;

/// The one decision question this card answers.
const QUESTION: &str = "What did we ask, where, and can we hold out?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("stoppage-call");

/// The honest line when the organization's view holds no call of the stoppage.
const NOT_HELD: &str = "The organization's view of this period holds no call of this stoppage: it was withdrawn or settled, it is another organization's, or it was put in another period.";

const PAY_UNKNOWN: &str = "not known. The view carries the pay of our own households only for a call at our own workplace, and only once the world discloses it.";
const FUND_ABSENT: &str = "none. This campaign keeps no fund behind a call.";
const FUND_UNKNOWN: &str = "not known for this period.";
const DUES_NONE: &str = "none. This campaign takes no dues from its members.";
const FORECAST_UNKNOWN: &str = "not known. There's no forecast of a call at this workplace.";
const ASK_FORECAST_UNKNOWN: &str = "not known. There's no forecast for that raise.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Stoppage],
    question: QUESTION,
    render,
};

/// One read of the request's own snapshot and one pure composition.
fn render(request: &CardRequest) -> CardOutcome {
    match &request.known {
        OrganizerKnowledge::Stoppage(facts) => CardOutcome::Rows(compose(facts)),
        other => access::known_gap(other, request.tick, NOT_HELD),
    }
}

/// One row: a label, and its value in the tone of a value or of a gap.
fn row(label: &str, value: impl Into<String>, tone: DossierTone) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: label.to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: value.into(),
            tone,
        },
    ]
}

fn known(label: &str, value: impl Into<String>) -> Vec<DossierSegment> {
    row(label, value, DossierTone::Bone)
}

fn gap(label: &str, why: &str) -> Vec<DossierSegment> {
    row(label, why, DossierTone::BoneDim)
}

/// A share in basis points as a percentage, to the hundredth, with no rounding.
fn share(basis_points: u16) -> String {
    format!("{}.{:02}%", basis_points / 100, basis_points % 100)
}

fn steps(asked_steps: u16) -> &'static str {
    if asked_steps == 1 {
        "step"
    } else {
        "steps"
    }
}

fn households(count: u32) -> String {
    format!(
        "{} member {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 {
            "household"
        } else {
            "households"
        }
    )
}

fn called_at(facts: &StoppageFacts) -> Vec<DossierSegment> {
    let mut row = known("Called at", String::new());
    row.pop();
    row.extend([
        access::name(facts.workplace.clone(), facts.at),
        access::segment(
            format!(" in period {}", facts.called_period),
            DossierTone::Bone,
        ),
    ]);
    row
}

/// Pure composition: the call, the ask, the pay, the fund, then the forecast.
#[must_use]
pub(crate) fn compose(facts: &StoppageFacts) -> Vec<Vec<DossierSegment>> {
    let mut rows = vec![
        called_at(facts),
        known(
            "Asked",
            format!(
                "{} more pay ({} {})",
                facts.asked_share,
                facts.asked_steps,
                steps(facts.asked_steps)
            ),
        ),
    ];
    rows.push(match facts.pay {
        Some(pay) => known(
            "Pay now",
            format!(
                "{} an hour on {} a period",
                human_numbers::money(i128::from(pay.rate_micros_per_hour)),
                tooltip::counted(u128::from(pay.member_hours), "member hour", "member hours")
            ),
        ),
        None => gap("Pay now", PAY_UNKNOWN),
    });
    fund_rows(&mut rows, facts.fund);
    forecast_rows(&mut rows, facts.forecast.as_ref());
    rows
}

fn fund_rows(rows: &mut Vec<Vec<DossierSegment>>, fund: Option<OrganizerStrikeFund>) {
    let Some(fund) = fund else {
        rows.push(gap("Fund", FUND_ABSENT));
        return;
    };
    match fund.flows {
        Some(flows) => {
            rows.push(known(
                "Fund",
                format!(
                    "{} as period {} opens",
                    human_numbers::money(flows.cash_micros),
                    flows.period
                ),
            ));
            rows.push(known(
                "Strike pay ordered",
                format!(
                    "{} to {} in period {}",
                    human_numbers::money(flows.strike_pay_micros),
                    households(flows.strike_pay_households),
                    flows.period
                ),
            ));
        }
        None => rows.push(gap("Fund", FUND_UNKNOWN)),
    }
    rows.push(match fund.dues_share_bps {
        Some(basis_points) => known(
            "Dues",
            format!(
                "{} of each member household's pay, every period",
                share(basis_points)
            ),
        ),
        None => gap("Dues", DUES_NONE),
    });
}

fn forecast_rows(rows: &mut Vec<Vec<DossierSegment>>, forecast: Option<&StoppageForecast>) {
    let Some(forecast) = forecast else {
        rows.push(gap("Forecast", FORECAST_UNKNOWN));
        return;
    };
    rows.push(known(
        "A period out costs the strikers",
        format!(
            "{} of pay",
            human_numbers::money(forecast.strikers_pay_micros)
        ),
    ));
    rows.push(known(
        "A period out costs the employer",
        format!(
            "{} of profit",
            human_numbers::money(forecast.lost_profit_micros)
        ),
    ));
    match &forecast.ask {
        Some(ask) => {
            rows.push(known(
                "A year of what is asked",
                human_numbers::money(ask.year_of_ask_micros),
            ));
            rows.push(known("Forecast", ask.outcome.clone()));
        }
        None => rows.push(gap("Forecast", ASK_FORECAST_UNKNOWN)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dossier_compose::Named;
    use crate::wiki::card::AskForecast;
    use crate::wiki::cards::fixtures;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_practice_contract::{OrganizerStrikeFundFlows, OrganizerStrikePay};

    fn facts() -> StoppageFacts {
        StoppageFacts {
            workplace: "Fixture workplace".into(),
            at: Named::OurWorkplace,
            called_period: 3,
            asked_steps: 2,
            asked_share: "5%".into(),
            pay: Some(OrganizerStrikePay {
                rate_micros_per_hour: 21_500_000,
                member_hours: 1200,
            }),
            fund: Some(OrganizerStrikeFund {
                dues_share_bps: Some(250),
                flows: Some(OrganizerStrikeFundFlows {
                    period: 3,
                    cash_micros: 1_234_560_000,
                    dues_households: 4,
                    strike_pay_households: 1,
                    strike_pay_micros: 86_000_000,
                }),
                closed: None,
            }),
            forecast: Some(StoppageForecast {
                strikers_pay_micros: 8_000_000_000,
                lost_profit_micros: 5_000_000_000,
                ask: Some(AskForecast {
                    year_of_ask_micros: 2_000_000_000,
                    outcome: "WINS after 3 periods".into(),
                }),
            }),
        }
    }

    // The play check of 2026-12-16, third run: fault 18.
    #[test]
    fn one_member_hour_is_singular() {
        let mut facts = facts();
        facts.pay = Some(OrganizerStrikePay {
            rate_micros_per_hour: 21_500_000,
            member_hours: 1,
        });
        assert_eq!(
            fixtures::lines(&compose(&facts))[2],
            "Pay now | $21.50 an hour on 1 member hour a period"
        );
    }

    #[test]
    fn the_call_shows_the_ask_the_pay_the_fund_and_the_forecast_in_order() {
        assert_eq!(
            fixtures::lines(&compose(&facts())),
            vec![
                "Called at | Fixture workplace in period 3",
                "Asked | 5% more pay (2 steps)",
                "Pay now | $21.50 an hour on 1,200 member hours a period",
                "Fund | $1,235 as period 3 opens",
                "Strike pay ordered | $86.00 to 1 member household in period 3",
                "Dues | 2.50% of each member household's pay, every period",
                "A period out costs the strikers | $8,000 of pay",
                "A period out costs the employer | $5,000 of profit",
                "A year of what is asked | $2,000",
                "Forecast | WINS after 3 periods",
            ]
        );
    }

    #[test]
    fn what_the_view_does_not_carry_is_stated_as_not_known_and_never_as_zero() {
        let bare = StoppageFacts {
            pay: None,
            fund: None,
            forecast: None,
            ..facts()
        };
        let shown = fixtures::lines(&compose(&bare));
        assert_eq!(
            shown[2..],
            [
                format!("Pay now | {PAY_UNKNOWN}"),
                format!("Fund | {FUND_ABSENT}"),
                format!("Forecast | {FORECAST_UNKNOWN}"),
            ]
        );
        assert!(shown.iter().all(|line| !line.contains('$')), "{shown:?}");

        let undisclosed = StoppageFacts {
            fund: Some(OrganizerStrikeFund::default()),
            forecast: Some(StoppageForecast {
                strikers_pay_micros: 8_000_000_000,
                lost_profit_micros: 5_000_000_000,
                ask: None,
            }),
            ..facts()
        };
        let shown = fixtures::lines(&compose(&undisclosed));
        assert!(
            shown.contains(&format!("Fund | {FUND_UNKNOWN}")),
            "{shown:?}"
        );
        assert!(shown.contains(&format!("Dues | {DUES_NONE}")), "{shown:?}");
        assert!(
            shown.contains(&format!("Forecast | {ASK_FORECAST_UNKNOWN}")),
            "{shown:?}"
        );
    }

    #[test]
    fn the_card_shows_the_same_record_in_both_views() {
        let known = fixtures::stoppage_request(OrganizerKnowledge::Stoppage(Box::new(facts())));
        let full = CardRequest {
            visibility: ObserverVisibility::FullObserver,
            ..known.clone()
        };
        assert_eq!(render(&known), CardOutcome::Rows(compose(&facts())));
        assert_eq!(render(&full), render(&known));
    }

    #[test]
    fn a_stoppage_the_view_does_not_hold_is_missing() {
        let request = fixtures::stoppage_request(OrganizerKnowledge::SubjectNotHeld);
        assert_eq!(render(&request), CardOutcome::Missing(NOT_HELD.to_owned()));
        // The facts of another subject never compose a stoppage card.
        let crossed = fixtures::stoppage_request(fixtures::known_agency());
        assert_eq!(render(&crossed), CardOutcome::Missing(NOT_HELD.to_owned()));
    }
}
