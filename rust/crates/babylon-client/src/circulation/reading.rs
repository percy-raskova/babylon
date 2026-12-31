//! The money and the work of one committed period, summed by place.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::{Held, JournalError};
use babylon_persistence::observer_reader::CountyBooks;
use babylon_persistence::production_observation::ProductionSnapshot;

use crate::turn_money::{Money, PaidFor, Place, Refusal};

/// What money that goes from one place to another is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Stream {
    /// Goods and services, and the bills for them.
    Trade,
    /// Taxes, public pay and relief, and public debt.
    Public,
    /// Profits paid out to owners.
    Profits,
    /// Wages of people who work in another place than they live in.
    Wages,
    /// Rent, and what is paid on a home.
    Homes,
    /// What people and organizations give without selling anything.
    Aid,
}

impl Stream {
    pub(crate) const ALL: [Self; 6] = [
        Self::Trade,
        Self::Public,
        Self::Profits,
        Self::Wages,
        Self::Homes,
        Self::Aid,
    ];

    const fn of(paid: &PaidFor) -> Self {
        match paid {
            PaidFor::Wages => Self::Wages,
            PaidFor::Profits => Self::Profits,
            PaidFor::Taxes | PaidFor::PublicMoney | PaidFor::PublicDebt => Self::Public,
            PaidFor::Rent | PaidFor::Mortgages => Self::Homes,
            PaidFor::Aid => Self::Aid,
            PaidFor::Services(_) | PaidFor::Goods | PaidFor::Bills | PaidFor::Other => Self::Trade,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Trade => "in trade",
            Self::Public => "in public money",
            Self::Profits => "in profits",
            Self::Wages => "in wages paid",
            Self::Homes => "in rent and mortgages",
            Self::Aid => "in aid",
        }
    }
}

/// An amount of each stream, in millionths of a dollar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Streams([u128; Stream::ALL.len()]);

impl Streams {
    pub(crate) const fn get(&self, stream: Stream) -> u128 {
        self.0[stream as usize]
    }

    pub(crate) const fn add(&mut self, stream: Stream, amount: u128) {
        let sum = &mut self.0[stream as usize];
        *sum = sum.saturating_add(amount);
    }

    pub(crate) fn all(&self) -> u128 {
        self.0
            .iter()
            .fold(0, |sum, amount| sum.saturating_add(*amount))
    }
}

/// People at the workplaces of a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Workers {
    pub(crate) employed: u64,
    /// Looking for work.
    pub(crate) reserve: u64,
}

impl Workers {
    pub(crate) const fn all(self) -> u64 {
        self.employed.saturating_add(self.reserve)
    }
}

/// What a region abroad and this country paid each other in a period, in millionths of a dollar. A company with workplaces
/// in many places here stands in none of them, and it is of this country too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WithRegion {
    /// For goods and work of the region.
    pub(crate) for_its_goods: u128,
    /// For goods and work of this country.
    pub(crate) for_ours: u128,
    /// The profits of the region that owners here got.
    pub(crate) profits_here: u128,
    /// The profits of this country that owners there got.
    pub(crate) profits_there: u128,
}

impl WithRegion {
    /// Every region's.
    fn all(money: &Money) -> BTreeMap<ForeignCounterpart, Self> {
        let regions = ForeignCounterpart::ALL.into_iter();
        regions
            .map(|region| (region, Self::of(money, region)))
            .collect()
    }

    pub(crate) fn of(money: &Money, region: ForeignCounterpart) -> Self {
        let there = Some(EconomicLocation::Foreign(region));
        let here = |end: &Place| !matches!(end, Some(EconomicLocation::Foreign(_)));
        let mut sums = Self::default();
        for (from, to, paid, amount) in money.flows.arrows() {
            let sum = match (Stream::of(paid), *from == there, *to == there) {
                (Stream::Trade, false, true) if here(from) => &mut sums.for_its_goods,
                (Stream::Trade, true, false) if here(to) => &mut sums.for_ours,
                (Stream::Profits, true, false) if here(to) => &mut sums.profits_here,
                (Stream::Profits, false, true) if here(from) => &mut sums.profits_there,
                _ => continue,
            };
            *sum = sum.saturating_add(amount);
        }
        sums
    }
}

/// One place of the country, with what its businesses held and who worked there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) cash: Held,
    pub(crate) stock: Held,
    /// What the goods sold in the period had cost.
    pub(crate) sold: u128,
    pub(crate) workers: Workers,
}

/// The money and the work of one period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// What went from the first place to the second.
    pub(crate) flows: BTreeMap<(EconomicLocation, EconomicLocation), Streams>,
    /// The places of the country, by the county that names each.
    pub(crate) places: BTreeMap<CountyGeoid, Standing>,
    /// The territories, which have no counties on the map.
    pub(crate) territories: BTreeMap<EconomicLocation, Standing>,
    /// Which counties keep one set of books.
    pub(crate) books: CountyBooks,
    /// What companies that stand in no one place took in from each place, and paid out there.
    pub(crate) companies: BTreeMap<EconomicLocation, (u128, u128)>,
    /// What each region abroad and the country paid each other.
    pub(crate) regions: BTreeMap<ForeignCounterpart, WithRegion>,
}

/// One end of a flow as the far side of a place sees it.
pub(crate) type Far = BTreeMap<EconomicLocation, Streams>;

impl Reading {
    /// Stands the turn's money at its places, with their books and who worked there.
    /// # Errors
    /// Refuses a sum that doesn't fit.
    pub(crate) fn of(money: &Money, production: &ProductionSnapshot) -> Result<Self, Refusal> {
        let mut reading = Self {
            books: money.books.clone(),
            regions: WithRegion::all(money),
            ..Self::default()
        };
        reading.take(money)?;
        for row in &money.held {
            if let Some(place) = reading.standing(row.place) {
                (place.cash, place.stock, place.sold) = (row.cash, row.stock, row.sold);
            }
        }
        let sites: BTreeMap<&str, EconomicLocation> = production
            .sites
            .iter()
            .map(|site| (site.id.as_str(), site.location))
            .collect();
        for pool in &production.staffing_accounts {
            let place = sites
                .get(pool.site_id.as_str())
                .and_then(|place| reading.standing(*place));
            if let Some(Standing { workers, .. }) = place {
                workers.employed = workers.employed.saturating_add(pool.employed);
                workers.reserve = workers.reserve.saturating_add(pool.reserve);
            }
        }
        Ok(reading)
    }

    /// Where the sums of a place go; `None` for a region abroad, whose own books are not told.
    fn standing(&mut self, place: EconomicLocation) -> Option<&mut Standing> {
        match place {
            EconomicLocation::County(county) => {
                Some(self.places.entry(county.geoid()).or_default())
            }
            EconomicLocation::Dependency(_) => Some(self.territories.entry(place).or_default()),
            EconomicLocation::Foreign(_) => None,
        }
    }

    /// Takes the turn's money in, with the few names that the maps have for what it was for.
    fn take(&mut self, money: &Money) -> Result<(), Refusal> {
        let streams = money
            .flows
            .along(|place| *place, Stream::of)
            .map_err(|_| Refusal::Money(JournalError::Projection))?;
        for (from, to, stream, amount) in streams.arrows() {
            match (*from, *to) {
                (Some(from), Some(to)) if from != to => {
                    self.flows
                        .entry((from, to))
                        .or_default()
                        .add(*stream, amount);
                }
                (None, Some(to)) => {
                    let (_, paid_out) = self.companies.entry(to).or_default();
                    *paid_out = paid_out.saturating_add(amount);
                }
                (Some(from), None) => {
                    let (took_in, _) = self.companies.entry(from).or_default();
                    *took_in = took_in.saturating_add(amount);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// All that went from one place to another, by what it was for.
    pub(crate) fn crossed(&self) -> Streams {
        let mut all = Streams::default();
        for streams in self.flows.values() {
            for stream in Stream::ALL {
                all.add(stream, streams.get(stream));
            }
        }
        all
    }

    /// The country's places and its territories as one.
    pub(crate) fn country(&self) -> Standing {
        self.places.values().chain(self.territories.values()).fold(
            Standing::default(),
            |mut all, place| {
                for (sum, held) in [(&mut all.cash, place.cash), (&mut all.stock, place.stock)] {
                    sum.opening = sum.opening.saturating_add(held.opening);
                    sum.closing = sum.closing.saturating_add(held.closing);
                }
                all.sold = all.sold.saturating_add(place.sold);
                let workers = &mut all.workers;
                workers.employed = workers.employed.saturating_add(place.workers.employed);
                workers.reserve = workers.reserve.saturating_add(place.workers.reserve);
                all
            },
        )
    }

    /// What came into a place and what left it, by the other end.
    pub(crate) fn both_ways(&self, place: CountyGeoid) -> (Far, Far) {
        let here = |end: EconomicLocation| matches!(end, EconomicLocation::County(county) if county.geoid() == place);
        let (mut into, mut out) = (Far::new(), Far::new());
        for ((from, to), streams) in &self.flows {
            if here(*to) {
                into.insert(*from, *streams);
            } else if here(*from) {
                out.insert(*to, *streams);
            }
        }
        (into, out)
    }
}

/// How many periods of the sales of this one a stock lasts; `None` where nothing was sold.
pub(crate) fn lasts(stock: u128, sold: u128) -> Option<f32> {
    (sold > 0).then(|| ratio(stock, sold))
}

/// One amount in another, to draw with.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a share to draw with needs three digits"
)]
pub(crate) fn ratio(part: u128, whole: u128) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64) as f32
    }
}

/// An amount in billions of dollars, to draw with.
pub(crate) fn billions(micros: u128) -> f32 {
    ratio(micros, 1_000_000_000_000_000)
}

#[cfg(test)]
pub(crate) mod support {
    use super::*;
    use crate::turn_money::Place;
    use babylon_persistence::turn_graph::Flows;

    pub(crate) fn county(code: &str) -> CountyGeoid {
        CountyGeoid::try_from(code).expect("a county")
    }

    pub(crate) fn place(key: &str) -> EconomicLocation {
        key.parse().expect("a place")
    }

    pub(crate) const BILLION: u128 = 1_000_000_000_000_000;

    fn flow(
        from: Option<&str>,
        to: Option<&str>,
        paid: PaidFor,
        billions: u128,
    ) -> (Place, Place, PaidFor, u128) {
        (from.map(place), to.map(place), paid, billions * BILLION)
    }

    /// Wayne, Cook and Los Angeles, with Canada.
    pub(crate) fn money() -> Money {
        let (wayne, cook, angeles) = ("county:26163", "county:17031", "county:06037");
        Money {
            flows: Flows::gather([
                flow(Some(wayne), Some(wayne), PaidFor::Wages, 9),
                flow(Some(wayne), Some(cook), PaidFor::Goods, 3),
                flow(Some(wayne), Some(cook), PaidFor::Taxes, 1),
                flow(Some(cook), Some(wayne), PaidFor::PublicMoney, 2),
                flow(Some(cook), Some(angeles), PaidFor::Profits, 4),
                flow(Some("foreign:canada"), Some(wayne), PaidFor::Goods, 5),
                flow(Some(cook), None, PaidFor::Profits, 7),
                flow(None, Some(angeles), PaidFor::Profits, 6),
            ])
            .expect("the money fits"),
            books: books(),
            held: [
                (wayne, 4, 2, 1),
                (cook, 8, 9, 3),
                ("foreign:canada", 50, 50, 9),
            ]
            .map(
                |(key, opening, closing, stock)| babylon_persistence::money_journal::PlaceBooks {
                    place: place(key),
                    cash: Held {
                        opening: opening * BILLION,
                        closing: closing * BILLION,
                    },
                    stock: Held {
                        opening: stock * BILLION,
                        closing: BILLION,
                    },
                    sold: 2 * BILLION,
                },
            )
            .to_vec(),
        }
    }

    pub(crate) fn books() -> CountyBooks {
        let own = ["26163", "17031", "06037"].map(|code| (county(code), county(code)));
        let shared =
            [("26125", "26163"), ("26099", "26163")].map(|(code, hub)| (county(code), county(hub)));
        CountyBooks::of(own.into_iter().chain(shared)).expect("the books")
    }

    /// The reading of [`money`], with people at work in Wayne.
    pub(crate) fn reading() -> Reading {
        let mut reading = Reading {
            books: books(),
            ..Reading::default()
        };
        let money = money();
        reading.take(&money).expect("the money fits");
        reading.regions = WithRegion::all(&money);
        for row in &money.held {
            if let Some(standing) = reading.standing(row.place) {
                *standing = Standing {
                    cash: row.cash,
                    stock: row.stock,
                    sold: row.sold,
                    workers: Workers {
                        employed: 900_000,
                        reserve: 100_000,
                    },
                };
            }
        }
        reading
    }
}

#[cfg(test)]
mod tests {
    use super::support::{self, BILLION};
    use super::*;

    #[test]
    fn money_between_two_places_is_summed_by_what_it_was_for() {
        let reading = support::reading();
        let of = |from, to| reading.flows[&(support::place(from), support::place(to))];
        let out = of("county:26163", "county:17031");
        assert_eq!(out.get(Stream::Trade), 3 * BILLION);
        assert_eq!(out.get(Stream::Public), BILLION);
        assert_eq!(out.all(), 4 * BILLION);
        let crossed = reading.crossed();
        assert_eq!(crossed.get(Stream::Trade), 8 * BILLION);
        assert_eq!(crossed.get(Stream::Public), 3 * BILLION);
        assert_eq!(crossed.get(Stream::Profits), 4 * BILLION);
        // Wages stay where they are paid until somebody lives elsewhere.
        assert_eq!(crossed.get(Stream::Wages), 0);
    }

    #[test]
    fn rent_mortgages_and_aid_are_never_trade() {
        for paid in [PaidFor::Rent, PaidFor::Mortgages] {
            assert_eq!(Stream::of(&paid), Stream::Homes);
        }
        assert_eq!(Stream::of(&PaidFor::Aid), Stream::Aid);
        assert_eq!(Stream::of(&PaidFor::PublicDebt), Stream::Public);
        assert_eq!(Stream::of(&PaidFor::Bills), Stream::Trade);
    }

    #[test]
    fn companies_in_no_one_place_are_told_apart_and_flow_nowhere() {
        let reading = support::reading();
        let ends = [
            (support::place("county:17031"), (7 * BILLION, 0)),
            (support::place("county:06037"), (0, 6 * BILLION)),
        ];
        assert_eq!(reading.companies, BTreeMap::from(ends));
        assert_eq!(reading.crossed().all(), 15 * BILLION);
    }

    #[test]
    fn a_place_knows_who_paid_it_and_whom_it_paid() {
        let (into, out) = support::reading().both_ways(support::county("26163"));
        let ends = |far: &Far| far.keys().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(ends(&into), ["county:17031", "foreign:canada"]);
        assert_eq!(ends(&out), ["county:17031"]);
    }

    #[test]
    fn the_country_is_its_places_without_the_regions_abroad() {
        let country = support::reading().country();
        assert_eq!(country.cash.opening, 12 * BILLION);
        assert_eq!(country.cash.closing, 11 * BILLION);
        assert_eq!(country.workers.all(), 2_000_000);
    }

    #[test]
    fn a_territory_counts_with_the_country_and_a_region_abroad_does_not() {
        let mut reading = support::reading();
        let before = reading.country();
        assert!(reading.standing(support::place("foreign:canada")).is_none());
        let island = reading
            .standing(support::place("dependency:630"))
            .expect("a territory holds its own");
        island.cash.closing = BILLION;
        assert_eq!(
            reading.country().cash.closing,
            before.cash.closing + BILLION
        );
        assert_eq!(reading.places.len(), 2);
    }

    #[test]
    fn a_stock_lasts_as_many_periods_as_the_sales_it_covers() {
        assert_eq!(lasts(3 * BILLION, 2 * BILLION), Some(1.5));
        assert_eq!(lasts(BILLION, 0), None);
    }
}
