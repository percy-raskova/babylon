//! Game copy for the earned, named topics in a partner observation.
use crate::human_numbers;
use crate::observer_ui;
use babylon_persistence::runtime_session::{
    OrganizerMaterialAidPreview, OrganizerObservation, OrganizerPartnerFacts, OrganizerReport,
    OrganizerReportCommodity, OrganizerView,
};

pub(super) fn parcel_label(quantity: u64) -> &'static str {
    if quantity == 1 {
        "parcel"
    } else {
        "parcels"
    }
}

/// "4 days of care for one person", where the unit is "person-day care", and "the public services 2 people need" for
/// the "person-period provision" of a public workplace; a unit of another form stands as it is.
pub(super) fn amount_of(count: u64, unit: &str) -> String {
    let number = observer_ui::grouped(count);
    if unit == "person-period provision" {
        return if count == 1 {
            "the public services one person needs".to_owned()
        } else {
            format!("the public services {number} people need")
        };
    }
    let Some((whose, what)) = unit.split_once("-day ") else {
        return format!("{number} {unit}");
    };
    let what = if what == "utility" {
        "power and water"
    } else {
        what
    };
    if count == 1 {
        format!("a day of {what} for one {whose}")
    } else {
        format!("{number} days of {what} for one {whose}")
    }
}

#[derive(Clone, Copy)]
pub(super) enum FoodMeasure {
    Opening {
        opening_stock: u64,
        required: u64,
    },
    Completed {
        consumed: u64,
        required: u64,
        unmet: u64,
    },
}

pub(super) struct FoodReading<'a> {
    pub row: &'a OrganizerObservation,
    pub commodity: &'a OrganizerReportCommodity,
    pub measure: FoodMeasure,
}

pub(super) fn latest_food_report(
    view: &OrganizerView,
    period: u64,
    actor: u64,
    matches_commodity: impl Fn(&OrganizerReportCommodity) -> bool,
) -> Option<FoodReading<'_>> {
    super::evidence::disclosed_reports(view, period)
        .filter(|row| row.subject_id == actor)
        .filter_map(|row| {
            let OrganizerReport::Partner { facts, .. } = &row.report else {
                return None;
            };
            let (commodity, measure) = match facts {
                OrganizerPartnerFacts::OpeningAssessment {
                    commodity,
                    opening_stock,
                    required,
                } => (
                    commodity,
                    FoodMeasure::Opening {
                        opening_stock: *opening_stock,
                        required: *required,
                    },
                ),
                OrganizerPartnerFacts::FoodProvision {
                    commodity,
                    consumed,
                    required,
                    unmet,
                    ..
                } => (
                    commodity,
                    FoodMeasure::Completed {
                        consumed: *consumed,
                        required: *required,
                        unmet: *unmet,
                    },
                ),
                _ => return None,
            };
            matches_commodity(commodity).then_some(FoodReading {
                row,
                commodity,
                measure,
            })
        })
        .max_by_key(|r| {
            (
                r.row.observed_period,
                r.row.acquired_period,
                r.row.observation_id,
            )
        })
}

pub(super) fn aid_food_report(view: &OrganizerView, aid: &OrganizerMaterialAidPreview) -> String {
    let latest = latest_food_report(view, view.period, aid.recipient_actor_id, |commodity| {
        commodity.good_id == aid.good_id && commodity.unit_id == aid.unit_id
    });
    let heading = |row: &OrganizerObservation, topic: &str| {
        let observed = row.observed_period;
        if observed == row.acquired_period {
            format!("Their {topic} in period {observed}")
        } else {
            format!(
                "Their {topic} in period {observed} (we heard in period {})",
                row.acquired_period
            )
        }
    };
    match latest {
        Some(FoodReading {
            row,
            measure:
                FoodMeasure::Opening {
                    opening_stock,
                    required,
                },
            ..
        }) => {
            let stock = observer_ui::grouped(opening_stock);
            let parcels = parcel_label(opening_stock);
            format!(
                "{} · {stock} {parcels} on hand, {} needed",
                heading(row, "pantry"),
                observer_ui::grouped(required)
            )
        }
        Some(FoodReading {
            row,
            measure: FoodMeasure::Completed {
                consumed, required, ..
            },
            ..
        }) => {
            let parcels = parcel_label(required);
            format!(
                "{} · ate {} of {} {parcels} needed",
                heading(row, "food"),
                observer_ui::grouped(consumed),
                observer_ui::grouped(required)
            )
        }
        _ => "We don't know how much food they have.".into(),
    }
}

pub(super) fn comparable(left: &OrganizerPartnerFacts, right: &OrganizerPartnerFacts) -> bool {
    use OrganizerPartnerFacts::{
        EssentialServices, FoodProvision, OpeningAssessment, ParticipationTime,
    };
    let same = |a: &OrganizerReportCommodity, b: &OrganizerReportCommodity| {
        a.good_id == b.good_id && a.unit_id == b.unit_id
    };
    match (left, right) {
        (OpeningAssessment { commodity: a, .. }, OpeningAssessment { commodity: b, .. })
        | (FoodProvision { commodity: a, .. }, FoodProvision { commodity: b, .. }) => same(a, b),
        (EssentialServices { services: a }, EssentialServices { services: b }) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(a, b)| same(&a.commodity, &b.commodity))
        }
        (ParticipationTime { labor_unit: a, .. }, ParticipationTime { labor_unit: b, .. }) => {
            a == b
        }
        _ => false,
    }
}

pub(super) fn prior<'a>(
    view: &'a OrganizerView,
    item: &OrganizerObservation,
    current_period: u64,
    facts: &OrganizerPartnerFacts,
) -> Option<(&'a OrganizerObservation, &'a OrganizerPartnerFacts)> {
    super::developments::earlier(view, item, current_period)
        .filter_map(|r| match &r.report {
            OrganizerReport::Partner {
                facts: previous, ..
            } if comparable(previous, facts) => Some((r, previous)),
            _ => None,
        })
        .max_by_key(|(r, _)| (r.observed_period, r.acquired_period, r.observation_id))
}

pub(super) fn headline(facts: &OrganizerPartnerFacts) -> String {
    match facts {
        OrganizerPartnerFacts::OpeningAssessment {
            opening_stock,
            required,
            ..
        } => format!(
            "They have {} parcels of food, and need {}",
            observer_ui::grouped(*opening_stock),
            observer_ui::grouped(*required)
        ),
        OrganizerPartnerFacts::FoodProvision {
            consumed, required, ..
        } => format!(
            "They ate {} of the {} parcels they needed",
            observer_ui::grouped(*consumed),
            observer_ui::grouped(*required)
        ),
        OrganizerPartnerFacts::EssentialServices { services } => services.first().map_or_else(
            || "The services they need".to_owned(),
            |s| {
                if s.unmet == 0 {
                    format!("{}: they had all they needed", s.commodity.label)
                } else {
                    format!(
                        "{}: short of {}",
                        s.commodity.label,
                        amount_of(s.unmet, &s.commodity.unit_label)
                    )
                }
            },
        ),
        OrganizerPartnerFacts::ParticipationTime { remaining, .. } => {
            format!(
                "They had {} hours left over",
                observer_ui::grouped(*remaining)
            )
        }
    }
}

/// What a partner's report comes to, in one plain sentence. Its figures are in [`detail`].
pub(super) fn plain(facts: &OrganizerPartnerFacts) -> String {
    use OrganizerPartnerFacts::{
        EssentialServices, FoodProvision, OpeningAssessment, ParticipationTime,
    };
    match facts {
        OpeningAssessment {
            commodity,
            required,
            opening_stock,
        } => format!(
            "they have {}, and need {}.",
            amount_of(*opening_stock, &commodity.unit_label),
            observer_ui::grouped(*required)
        ),
        FoodProvision {
            commodity,
            required,
            unmet,
            ..
        } => {
            if *unmet == 0 {
                "they had all the food they needed.".to_owned()
            } else {
                format!(
                    "they went short of {}, out of the {} they needed.",
                    amount_of(*unmet, &commodity.unit_label),
                    observer_ui::grouped(*required)
                )
            }
        }
        EssentialServices { services } => {
            let short: Vec<String> = services
                .iter()
                .filter(|service| service.unmet > 0)
                .map(|service| amount_of(service.unmet, &service.commodity.unit_label))
                .collect();
            if services.is_empty() {
                "they shared what services they need.".to_owned()
            } else if short.is_empty() {
                "every service they needed came through.".to_owned()
            } else {
                format!("they went without {}.", short.join(" and "))
            }
        }
        ParticipationTime { remaining, .. } => format!(
            "their households had {} hours left at the close.",
            observer_ui::grouped(*remaining)
        ),
    }
}

pub(super) fn detail(facts: &OrganizerPartnerFacts) -> String {
    use OrganizerPartnerFacts::{
        EssentialServices, FoodProvision, OpeningAssessment, ParticipationTime,
    };
    match facts {
        OpeningAssessment { commodity, required, opening_stock } => format!(
            "They had {} in the house, and need {} a period.",
            amount_of(*opening_stock, &commodity.unit_label),
            observer_ui::grouped(*required)
        ),
        FoodProvision { commodity,required,consumed,unmet,closing,purchased,settled_micros } => {
            let fed = if *unmet == 0 {
                format!(
                    "They ate all they needed, {},",
                    amount_of(*required, &commodity.unit_label)
                )
            } else {
                format!(
                    "They went short of {}: they ate {} of the {} they needed,",
                    amount_of(*unmet, &commodity.unit_label),
                    observer_ui::grouped(*consumed),
                    observer_ui::grouped(*required)
                )
            };
            format!(
                "{fed} and had {} left. They bought {} for {}.",
                observer_ui::grouped(*closing),
                observer_ui::grouped(*purchased),
                human_numbers::money(*settled_micros)
            )
        }
        EssentialServices { services } => services.iter().map(|service| format!(
            "{}: they went {}. They needed {}; {} were provided, and they used {}. {} were left over, and {} ran out. They paid {} and got {} back.",
            service.commodity.label,
            if service.unmet == 0 {
                "short of nothing".to_owned()
            } else {
                format!("short of {}", amount_of(service.unmet, &service.commodity.unit_label))
            },
            observer_ui::grouped(service.required),observer_ui::grouped(service.performed),observer_ui::grouped(service.satisfied),
            observer_ui::grouped(service.unused),observer_ui::grouped(service.expired),
            human_numbers::money(service.settled_micros),human_numbers::money(service.refunded_micros)
        )).collect::<Vec<_>>().join("\n"),
        ParticipationTime { attended,protected,unpaid,contributed,remaining,.. } => format!(
            "They had {} hours left over. They spent {} at work, kept {} for themselves, spent {} on unpaid work at home and gave {} to others.",
            observer_ui::grouped(*remaining),observer_ui::grouped(*attended),observer_ui::grouped(*protected),
            observer_ui::grouped(*unpaid),observer_ui::grouped(*contributed)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::amount_of;

    #[test]
    fn a_day_of_a_service_is_counted_in_days() {
        assert_eq!(
            amount_of(4, "person-day care"),
            "4 days of care for one person"
        );
        assert_eq!(
            amount_of(1, "household-day housing"),
            "a day of housing for one household"
        );
        assert_eq!(
            amount_of(3, "person-day utility"),
            "3 days of power and water for one person"
        );
        assert_eq!(amount_of(1_200, "parcel"), "1,200 parcel");
        assert_eq!(
            amount_of(2, "person-period provision"),
            "the public services 2 people need"
        );
    }
}
