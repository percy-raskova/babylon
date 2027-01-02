//! What the head of the empire shows of one period, from the page of the world abroad.

use std::cmp::{Ordering, Reverse};
use std::collections::VecDeque;

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::runtime_session::{AbroadPage, RegionAbroad, RegionHolder};

use crate::human_numbers;
use crate::organizer::abroad;

/// An hour worked, in the unit a pay is counted in.
pub(super) const HOUR: u64 = 1_000_000;

/// The third world, in the jaws from the left: the places that ADR334 V1 calls drained.
const GRIP: [ForeignCounterpart; 6] = [
    ForeignCounterpart::SubSaharanAfrica,
    ForeignCounterpart::India,
    ForeignCounterpart::RemainingAsiaPacific,
    ForeignCounterpart::WestAsiaNorthAfrica,
    ForeignCounterpart::LatinAmericaCaribbean,
    ForeignCounterpart::Mexico,
];
/// The first world beside this country, on the crown from the left: the core of ADR334 V1.
const CROWN: [ForeignCounterpart; 4] = [
    ForeignCounterpart::RemainingEurope,
    ForeignCounterpart::EuropeanUnion,
    ForeignCounterpart::Canada,
    ForeignCounterpart::Japan,
];
/// The rivals of ADR334 V1, which make machines and keep their profit. They stand outside the beast, and their hours are
/// in neither of its jaws.
const RIVALS: [ForeignCounterpart; 2] = [ForeignCounterpart::China, ForeignCounterpart::Russia];

/// What the pay of one place is worth, at the world's average pay. It is a sum over people of whom some are paid past
/// the hours they give and some short of them, so both parts are kept, and neither hides the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sight {
    pub(super) name: String,
    /// The region it is of. The country itself and the third world as a whole are none.
    pub(super) region: Option<EconomicLocation>,
    /// The hours its people gave for their wages, on the clock and at home.
    pub(super) given: u64,
    /// The hours their pay brings back, nobody counted for more than they gave (ADR425 C4).
    pub(super) back: u64,
    /// Φ: the hours that those paid past what they gave get beyond it.
    pub(super) beyond: u64,
    /// The first period in which its people held it, so that its hours no longer come here.
    pub(super) free: Option<u64>,
}

impl Sight {
    fn of(row: &RegionAbroad) -> Self {
        Self {
            name: abroad::title(row),
            region: Some(row.region),
            given: row.standing.hours_given,
            back: row.standing.hours_back,
            beyond: row.standing.hours_beyond,
            free: row.loss.map(|loss| loss.since),
        }
    }

    /// W: the hours that all of its pay is worth.
    pub(super) const fn worth(&self) -> u64 {
        self.back.saturating_add(self.beyond)
    }

    /// What the pay of one hour is worth on the average, in millionths of an hour.
    pub(super) fn micro_hours(&self) -> u64 {
        self.of_an_hour(self.worth())
    }

    /// `hours` for each hour given, in millionths of an hour.
    pub(super) fn of_an_hour(&self, hours: u64) -> u64 {
        (u128::from(hours) * u128::from(HOUR))
            .checked_div(u128::from(self.given))
            .and_then(|hours| u64::try_from(hours).ok())
            .unwrap_or(0)
    }

    /// The hours that those paid less than they give don't get back. In a place that is free there are none.
    pub(super) const fn short(&self) -> u64 {
        if self.free.is_some() {
            0
        } else {
            self.given.saturating_sub(self.back)
        }
    }
}

/// Whose hours a tooth holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ToothKind {
    /// Hours that people abroad give past what their pay brings back.
    Abroad,
    /// Hours that people here give past what their pay brings back.
    Here,
    /// Hours that people here are paid for past the hours they give: Φ.
    Got,
    /// Hours that some people abroad are paid for past the hours they give.
    GotAbroad,
}

/// The hours of one place in one jaw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tooth {
    pub(super) kind: ToothKind,
    pub(super) name: String,
    pub(super) hours: u64,
}

/// How much of the country's imperial rent is gone since the last period in which every region was open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Loss {
    /// That period.
    pub(super) since: u64,
    /// The rent in it, in hours.
    pub(super) before: u64,
    /// The rent now, in hours.
    pub(super) now: u64,
}

impl Loss {
    /// `None` while every region is open, and where the period before the first break held no rent.
    pub(super) fn of(page: &AbroadPage) -> Option<Self> {
        let first = page
            .regions
            .iter()
            .filter_map(|row| row.loss)
            .min_by_key(|loss| loss.since)?;
        (first.home.rent_hours > 0).then_some(Self {
            since: first.since.saturating_sub(1),
            before: first.home.rent_hours,
            now: page.home.rent_hours,
        })
    }

    /// The part that is left, from 0 to 1.
    pub(super) fn left(self) -> f32 {
        // Whole thousandths: a drawing needs no finer, and they are exact as a float's counts.
        let thousandths = u128::from(self.now.min(self.before)) * 1_000 / u128::from(self.before);
        f32::from(u16::try_from(thousandths).unwrap_or(1_000)) / 1_000.0
    }

    /// Of every hundred hours, those that are gone; less than nothing where there is more now.
    fn hundredths(self) -> i128 {
        let (before, now) = (i128::from(self.before), i128::from(self.now));
        let twice = (before - now) * 200;
        (twice + before * twice.signum()) / (before * 2)
    }

    /// The change in words, or nothing where it rounds to none.
    pub(super) fn words(self) -> Option<[String; 2]> {
        let part = self.hundredths();
        let way = match part {
            0 => return None,
            1.. => "Down",
            _ => "Up",
        };
        Some([
            format!("{way} {}%", part.abs()),
            format!("since period {}", self.since),
        ])
    }
}

/// How the sign burns: its brightness, and the share of the rent that is gone. While no region has left it burns whole.
pub(super) fn burning(loss: Option<Loss>) -> (f32, f32) {
    let left = loss.map_or(1.0, Loss::left);
    (left, 1.0 - left)
}

/// What the plate shows of one period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub(super) period: u64,
    pub(super) here: Sight,
    /// Φ: what people here are paid past the hours they give, in hours.
    pub(super) rent: u64,
    pub(super) loss: Option<Loss>,
    /// The places that rulers on a cut hold, together; `None` once every one of them is free.
    pub(super) third: Option<Sight>,
    pub(super) crown: Vec<Sight>,
    pub(super) grip: Vec<Sight>,
    pub(super) rivals: Vec<Sight>,
    /// Who gives hours. A place that is free keeps an empty one, and its gap stays in the jaw.
    pub(super) upper: Vec<Tooth>,
    /// Who takes them.
    pub(super) lower: Vec<Tooth>,
}

/// The places of `order` that the page counts, in that order.
fn in_order<'a>(page: &'a AbroadPage, order: &[ForeignCounterpart]) -> Vec<&'a RegionAbroad> {
    order
        .iter()
        .filter_map(|place| {
            page.regions
                .iter()
                .find(|row| row.region == EconomicLocation::Foreign(*place))
        })
        .collect()
}

fn third_world(page: &AbroadPage) -> Option<Sight> {
    let held = page
        .regions
        .iter()
        .filter(|row| row.loss.is_none() && row.standing.holder == RegionHolder::RulersOnACut);
    let mut sum = Sight {
        name: "The third world".into(),
        region: None,
        given: 0,
        back: 0,
        beyond: 0,
        free: None,
    };
    for row in held {
        sum.given = sum.given.checked_add(row.standing.hours_given)?;
        sum.back = sum.back.checked_add(row.standing.hours_back)?;
        sum.beyond = sum.beyond.checked_add(row.standing.hours_beyond)?;
    }
    (sum.given > 0).then_some(sum)
}

/// Who takes hours: the largest in the middle, and the others by turns on either side of it.
fn lower_jaw<'a>(here: &Sight, abroad: impl Iterator<Item = &'a Sight>) -> Vec<Tooth> {
    let mut takes: Vec<_> = abroad
        .map(|sight| (ToothKind::GotAbroad, sight))
        .chain([(ToothKind::Got, here)])
        .filter(|(_, sight)| sight.beyond > 0)
        .collect();
    takes.sort_by_key(|(_, sight)| Reverse(sight.beyond));
    let mut jaw = VecDeque::new();
    for (at, (kind, sight)) in takes.into_iter().enumerate() {
        let tooth = Tooth {
            kind,
            name: sight.name.clone(),
            hours: sight.beyond,
        };
        if at % 2 == 0 {
            jaw.push_back(tooth);
        } else {
            jaw.push_front(tooth);
        }
    }
    jaw.into()
}

impl Head {
    /// `None` where nobody here was paid a wage in the period, as before the first one closes.
    pub(super) fn of(page: &AbroadPage) -> Option<Self> {
        let here = Sight {
            name: "The United States".into(),
            region: None,
            given: page.wage_work.given,
            back: page
                .wage_work
                .commanded
                .saturating_sub(page.home.rent_hours),
            beyond: page.home.rent_hours,
            free: None,
        };
        if here.given == 0 || here.worth() == 0 {
            return None;
        }
        let sights = |order: &[ForeignCounterpart]| -> Vec<Sight> {
            in_order(page, order).into_iter().map(Sight::of).collect()
        };
        let (crown, grip) = (sights(&CROWN), sights(&GRIP));
        let tooth = |kind, name: &str, hours| Tooth {
            kind,
            name: name.into(),
            hours,
        };
        let mut upper: Vec<_> = grip
            .iter()
            .chain(&crown)
            .map(|sight| tooth(ToothKind::Abroad, &sight.name, sight.short()))
            .collect();
        upper.push(tooth(ToothKind::Here, &here.name, here.short()));
        let lower = lower_jaw(&here, crown.iter().chain(&grip));
        Some(Self {
            period: page.period,
            rent: here.beyond,
            here,
            loss: Loss::of(page),
            third: third_world(page),
            crown,
            grip,
            rivals: sights(&RIVALS),
            upper,
            lower,
        })
    }
}

/// Whole hours at a glance, "73.5 billion hours".
pub(super) fn hours(hours: u64) -> String {
    human_numbers::hours_at_a_glance(u128::from(hours) * u128::from(HOUR))
}

/// `micros` of an hour in tenths, "1.9".
fn tenths(micros: u64) -> String {
    let tenths = micros.saturating_add(50_000) / 100_000;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// What the pay of one hour is worth on the average, "1.9 hours".
pub(super) fn worth_of_an_hour(sight: &Sight) -> String {
    let worth = tenths(sight.micro_hours());
    let unit = if worth == "1.0" { "hour" } else { "hours" };
    format!("{worth} {unit}")
}

/// Which way Φ of one hour goes, once it is rounded as it is told: to these people, or from them.
pub(super) fn goes_to(sight: &Sight) -> Ordering {
    let worth = sight.micro_hours();
    if worth.abs_diff(HOUR) < 50_000 {
        Ordering::Equal
    } else {
        worth.cmp(&HOUR)
    }
}

/// Φ of one hour: what its pay is worth past the hour, or how far it falls short, as "+1.1 h".
pub(super) fn phi(sight: &Sight) -> String {
    let sign = match goes_to(sight) {
        Ordering::Equal => "",
        Ordering::Greater => "+",
        Ordering::Less => "\u{2212}",
    };
    format!("{sign}{} h", tenths(sight.micro_hours().abs_diff(HOUR)))
}
