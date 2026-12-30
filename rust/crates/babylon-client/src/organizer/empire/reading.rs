//! What the head of the empire shows of one period, from the page of the world abroad.

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::runtime_session::{AbroadPage, RegionAbroad, RegionHolder};

use crate::human_numbers;
use crate::organizer::abroad;

/// An hour worked, in the unit a pay is counted in.
pub(super) const HOUR: u64 = 1_000_000;

/// The places the jaws hold, from the left. China is the one of them that no rulers on a cut hold (ADR334 V8): it stands
/// in the row, because its people get back less than they give, and it is not summed with the third world.
const GRIP: [ForeignCounterpart; 7] = [
    ForeignCounterpart::SubSaharanAfrica,
    ForeignCounterpart::India,
    ForeignCounterpart::RemainingAsiaPacific,
    ForeignCounterpart::WestAsiaNorthAfrica,
    ForeignCounterpart::LatinAmericaCaribbean,
    ForeignCounterpart::Mexico,
    ForeignCounterpart::China,
];
/// The rest, on the crown from the left.
const CROWN: [ForeignCounterpart; 5] = [
    ForeignCounterpart::RemainingEurope,
    ForeignCounterpart::EuropeanUnion,
    ForeignCounterpart::Canada,
    ForeignCounterpart::Japan,
    ForeignCounterpart::Russia,
];

/// What an hour of work brings back in one place, at the world's average pay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sight {
    pub(super) name: String,
    /// The hours its people gave for their wages, on the clock and at home.
    pub(super) given: u64,
    /// The hours their pay brings back. Abroad nobody is counted for more than they gave (ADR425 C4).
    pub(super) back: u64,
    /// The first period in which its people held it, so that its hours no longer come here.
    pub(super) free: Option<u64>,
}

impl Sight {
    fn of(row: &RegionAbroad) -> Self {
        Self {
            name: abroad::title(row),
            given: row.standing.hours_given,
            back: row.standing.hours_back,
            free: row.loss.map(|loss| loss.since),
        }
    }

    /// What the pay of one hour is worth, in millionths of an hour.
    pub(super) fn micro_hours(&self) -> u64 {
        (u128::from(self.back) * u128::from(HOUR))
            .checked_div(u128::from(self.given))
            .and_then(|hours| u64::try_from(hours).ok())
            .unwrap_or(0)
    }

    /// The hours it gives past those that come back.
    pub(super) const fn short(&self) -> u64 {
        self.given.saturating_sub(self.back)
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
        given: 0,
        back: 0,
        free: None,
    };
    for row in held {
        sum.given = sum.given.checked_add(row.standing.hours_given)?;
        sum.back = sum.back.checked_add(row.standing.hours_back)?;
    }
    (sum.given > 0).then_some(sum)
}

impl Head {
    /// `None` where nobody here was paid a wage in the period, as before the first one closes.
    pub(super) fn of(page: &AbroadPage) -> Option<Self> {
        let here = Sight {
            name: "The United States".into(),
            given: page.wage_work.given,
            back: page.wage_work.commanded,
            free: None,
        };
        if here.given == 0 || here.back == 0 {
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
            .map(|sight| {
                let gives = if sight.free.is_some() {
                    0
                } else {
                    sight.short()
                };
                tooth(ToothKind::Abroad, &sight.name, gives)
            })
            .collect();
        // Those paid for more than they give get Φ; what the whole country gets past its hours is less by what the
        // others here give.
        let rent = page.home.rent_hours;
        let left_out = (rent + here.given).saturating_sub(here.back);
        upper.push(tooth(ToothKind::Here, &here.name, left_out));
        let lower = vec![tooth(ToothKind::Got, &here.name, rent)];
        Some(Self {
            period: page.period,
            here,
            rent,
            loss: Loss::of(page),
            third: third_world(page),
            crown,
            grip,
            upper,
            lower,
        })
    }
}

/// Whole hours at a glance, "73.5 billion hours".
pub(super) fn hours(hours: u64) -> String {
    human_numbers::hours_at_a_glance(u128::from(hours) * u128::from(HOUR))
}

/// Φ of one hour: what its pay is worth past the hour, or how far it falls short, as "+1.1 h".
pub(super) fn phi(sight: &Sight) -> String {
    let worth = sight.micro_hours();
    let tenths = worth.abs_diff(HOUR).saturating_add(50_000) / 100_000;
    let sign = if tenths == 0 {
        ""
    } else if worth > HOUR {
        "+"
    } else {
        "\u{2212}"
    };
    format!("{sign}{}.{} h", tenths / 10, tenths % 10)
}
