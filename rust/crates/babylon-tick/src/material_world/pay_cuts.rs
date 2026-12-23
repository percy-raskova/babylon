//! The cuts of pay at a close, as the period's news reads them (ADR323, PF4 and PF15): each one in the
//! organization's county, and the rest of the country counted.
//!
//! A cut is public record: the events design's E4 makes it news for everyone, member or not. The
//! close decides each step of pay (`PayStepReceipt`) and the successor holds the new rate; the receipts of the
//! period hold the rate its hours were paid at. The two together are the step, so a saved game that is opened
//! again reads the same cuts from the period it stored, and nothing more is kept for them.
//!
//! The reading writes nothing the register keeps.
use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{CircuitAccounting, LaborCompensation, SiteId, UnitId};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPayCut, OrganizerPayCuts, OrganizerStrikeTerms,
};

use super::{MaterialTickReceipts, MaterialWorldError, MaterialWorldRegister};

/// A workplace and its unit of hours.
type Place = (SiteId, UnitId);

/// What a workplace paid in the period that closed, and the hours of one person there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Paid {
    /// The highest rate of an hour of its rows, as staffing reads its one rate.
    rate: Option<Currency>,
    hours_per_person: u64,
    /// Whether its people live in a county, not in a region abroad or a dependency.
    in_the_counties: bool,
}

/// What the reading of pay cuts takes from the receipts of the period that closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayCutReceipts {
    period: u64,
    places: BTreeMap<Place, Paid>,
}

impl PayCutReceipts {
    /// The rate and the hours of a person at each workplace of the period `receipts` closed.
    #[must_use]
    pub fn of(receipts: &MaterialTickReceipts) -> Self {
        let mut places: BTreeMap<Place, Paid> = BTreeMap::new();
        for row in &receipts.member_labor_use {
            if let LaborCompensation::Wage(rate) = row.compensation {
                let paid = places.entry((row.site_id, row.unit_id)).or_default();
                paid.rate = paid.rate.max(Some(rate));
            }
        }
        for row in &receipts.staffing_members {
            if let Some(paid) = places.get_mut(&(row.site_id, row.unit_id)) {
                paid.hours_per_person = row.hours_per_person;
                paid.in_the_counties |=
                    matches!(row.member.residence(), EconomicLocation::County(_));
            }
        }
        Self {
            period: receipts.resolve_tick,
            places,
        }
    }

    /// The period closed.
    #[must_use]
    pub const fn period(&self) -> u64 {
        self.period
    }
}

/// The rate of an hour at each workplace of the organization's county as its campaign opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpeningPay(BTreeMap<Place, Currency>);

/// The workplaces of the organization's county the campaign captured, its own first.
pub(crate) fn county_places(config: &OrganizerConfig) -> impl Iterator<Item = Place> + '_ {
    config
        .strike
        .into_iter()
        .chain(config.county_workplaces.iter().map(|row| row.workplace))
        .map(place_of)
}

fn place_of(terms: OrganizerStrikeTerms) -> Place {
    (
        SiteId::from_bytes(terms.site_id),
        UnitId::from_bytes(terms.unit_id),
    )
}

/// The rates `opening`, the campaign's tick-zero register, pays at the workplaces of the organization's county:
/// none where the campaign has no organizer or no money.
#[must_use]
pub fn opening_pay(opening: &MaterialWorldRegister) -> OpeningPay {
    let (Some(config), CircuitAccounting::Monetary(economy)) =
        (opening.organizer_config(), &opening.state().accounting)
    else {
        return OpeningPay::default();
    };
    let rates = babylon_material_circuit::workplace_rates(economy);
    OpeningPay(
        county_places(config)
            .filter_map(|place| Some((place, *rates.get(&place)?)))
            .collect(),
    )
}

/// A cut of pay at a workplace, before the campaign's opening rate is set beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cut {
    old: Currency,
    new: Currency,
    workers: u64,
}

/// The cuts of pay at the close `register` completed: where the rate from the next period is under the rate of the
/// period `receipts` are of, with the people at work there for it. Each one at a workplace of the organization's
/// county is a row, in site and unit order, beside the rate the campaign opened with (`opening`); those of the
/// other counties are counted. None where the campaign has no organizer or no money, or the receipts are of
/// another period.
///
/// # Errors
/// `Arithmetic` where a count leaves `u64`; `Wire` where `opening` holds no rate for a workplace of the county.
pub fn pay_cuts(
    register: &MaterialWorldRegister,
    receipts: &PayCutReceipts,
    opening: &OpeningPay,
) -> Result<Option<OrganizerPayCuts>, MaterialWorldError> {
    let Some(cuts) = cuts(register, receipts)? else {
        return Ok(None);
    };
    let mut news = OrganizerPayCuts::default();
    let county: BTreeSet<Place> = register
        .organizer_config()
        .into_iter()
        .flat_map(county_places)
        .collect();
    for (place, cut) in cuts {
        if county.contains(&place) {
            let opened = opening.0.get(&place).ok_or(MaterialWorldError::Wire)?;
            news.county.push(OrganizerPayCut {
                workplace: OrganizerStrikeTerms {
                    site_id: place.0.as_bytes(),
                    unit_id: place.1.as_bytes(),
                },
                old_rate_micros_per_hour: cut.old.micro_units(),
                new_rate_micros_per_hour: cut.new.micro_units(),
                opening_rate_micros_per_hour: opened.micro_units(),
                workers: cut.workers,
            });
        } else {
            news.elsewhere_workplaces = sum(news.elsewhere_workplaces, 1)?;
            news.elsewhere_workers = sum(news.elsewhere_workers, cut.workers)?;
        }
    }
    Ok(Some(news))
}

fn sum(left: u64, right: u64) -> Result<u64, MaterialWorldError> {
    left.checked_add(right)
        .ok_or(MaterialWorldError::Arithmetic)
}

/// Whether `disclosed` are the cuts `register` and `receipts` give. The two hold no opening rate, so that figure
/// is the disclosure's own; a workplace the disclosure leaves out has none, and is refused.
#[must_use]
pub fn pay_cuts_answer(
    register: &MaterialWorldRegister,
    receipts: &PayCutReceipts,
    disclosed: &OrganizerPayCuts,
) -> bool {
    let opening = OpeningPay(
        disclosed
            .county
            .iter()
            .map(|row| {
                (
                    place_of(row.workplace),
                    Currency::from_micro_units(row.opening_rate_micros_per_hour),
                )
            })
            .collect(),
    );
    pay_cuts(register, receipts, &opening).is_ok_and(|news| news.as_ref() == Some(disclosed))
}

/// Every cut of pay in the counties at the close, by workplace.
fn cuts(
    register: &MaterialWorldRegister,
    receipts: &PayCutReceipts,
) -> Result<Option<BTreeMap<Place, Cut>>, MaterialWorldError> {
    let (Some(_), CircuitAccounting::Monetary(economy)) =
        (register.organizer_config(), &register.state().accounting)
    else {
        return Ok(None);
    };
    if receipts.period != register.completed_tick() {
        return Ok(None);
    }
    let rates = babylon_material_circuit::workplace_rates(economy);
    let mut cuts: BTreeMap<Place, Cut> = receipts
        .places
        .iter()
        .filter(|(_, paid)| paid.in_the_counties)
        .filter_map(|(&place, paid)| {
            let (old, new) = (paid.rate?, *rates.get(&place)?);
            (new < old).then_some((
                place,
                Cut {
                    old,
                    new,
                    workers: 0,
                },
            ))
        })
        .collect();
    for (place, hours) in waged_hours(register, &cuts)? {
        // A workplace of the close has a schedule above nothing; one with none has nobody to count.
        let workers = receipts
            .places
            .get(&place)
            .and_then(|paid| hours.checked_div(paid.hours_per_person));
        if let (Some(cut), Some(workers)) = (cuts.get_mut(&place), workers) {
            cut.workers = workers;
        }
    }
    Ok(Some(cuts))
}

/// The hours the waged people of each of `places` have on the rolls as the next period opens.
fn waged_hours(
    register: &MaterialWorldRegister,
    places: &BTreeMap<Place, Cut>,
) -> Result<BTreeMap<Place, u64>, MaterialWorldError> {
    let state = register.state();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let place_of_member: BTreeMap<_, _> = economy
        .employment
        .iter()
        .filter(|terms| matches!(terms.compensation, LaborCompensation::Wage(_)))
        .map(|terms| (terms.member_id, (terms.site_id, terms.unit_id)))
        .filter(|(_, place)| places.contains_key(place))
        .collect();
    let mut hours = BTreeMap::new();
    for row in economy
        .member_labor
        .iter()
        .filter(|row| row.period == state.period)
    {
        if let Some(place) = place_of_member.get(&row.member_id) {
            let total = hours.entry(*place).or_insert(0_u64);
            *total = sum(*total, row.available_hours)?;
        }
    }
    Ok(hours)
}
