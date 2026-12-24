//! Which counties keep one set of books (ADR522).
//!
//! The economy counts places, not counties. A place is one county the opening counts alone, or the
//! hub of one or more groups of counties whose homes, workplaces and money it counts together. A
//! figure of a place is every county's in it, so whoever shows one names them.

use super::class_graph;
use super::{ObserverEconomyError, ObserverEconomyReader};
use crate::economic_content::EconomicContentHandle;
use crate::identity::CampaignId;
use crate::national_economy::grain::{
    CapturedCatchment, ContributionDestination, CountyContribution,
};
use babylon_kernel::geography::CountyGeoid;
use std::collections::BTreeMap;

/// The counties of each place, and the place of each county.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountyBooks {
    /// Each place, by the county that names it, with its counties in code order.
    places: BTreeMap<CountyGeoid, Vec<CountyGeoid>>,
    place_of: BTreeMap<CountyGeoid, CountyGeoid>,
}

impl CountyBooks {
    /// The books of `rows`, each a county with the place its figures stand in. A county given twice is refused.
    #[must_use]
    pub fn of(rows: impl IntoIterator<Item = (CountyGeoid, CountyGeoid)>) -> Option<Self> {
        let mut books = Self::default();
        for (county, place) in rows {
            if books.place_of.insert(county, place).is_some() {
                return None;
            }
            books.places.entry(place).or_default().push(county);
        }
        for counties in books.places.values_mut() {
            counties.sort_unstable();
        }
        Some(books)
    }

    /// Each county with its place, in code order.
    pub(super) fn rows(&self) -> impl Iterator<Item = (CountyGeoid, CountyGeoid)> + '_ {
        self.place_of
            .iter()
            .map(|(county, place)| (*county, *place))
    }

    /// The place that holds the county's figures; `None` for a county the opening does not count.
    #[must_use]
    pub fn place_of(&self, county: CountyGeoid) -> Option<CountyGeoid> {
        self.place_of.get(&county).copied()
    }

    /// The counties whose figures the place holds, in code order.
    #[must_use]
    pub fn counties(&self, place: CountyGeoid) -> &[CountyGeoid] {
        self.places.get(&place).map_or(&[], Vec::as_slice)
    }
}

/// The books of the opening in `content`.
pub(super) fn of_opening(
    content: &EconomicContentHandle,
) -> Result<CountyBooks, ObserverEconomyError> {
    let witness = content
        .foundation()
        .graph_foundation()
        .content_bundle()
        .economic_catalog()
        .and_then(|catalog| catalog.national_generation())
        .ok_or(ObserverEconomyError::ScenarioMismatch)?;
    rows(&witness.catchments, &witness.counties)
        .and_then(CountyBooks::of)
        .ok_or(ObserverEconomyError::InvalidProjection)
}

/// Each county with its place: itself where the opening counts it alone, else the hub of its group.
fn rows(
    groups: &[CapturedCatchment],
    counties: &[CountyContribution],
) -> Option<Vec<(CountyGeoid, CountyGeoid)>> {
    let hubs: BTreeMap<_, _> = groups
        .iter()
        .map(|group| (group.id, group.key.hub))
        .collect();
    counties
        .iter()
        .map(|row| {
            let place = match row.destination {
                ContributionDestination::Detailed(county) => county,
                ContributionDestination::Representative { catchment, .. } => {
                    *hubs.get(&catchment)?
                }
            };
            Some((row.controls.county, place))
        })
        .collect()
}

impl ObserverEconomyReader {
    /// Which counties keep one set of books in the campaign of an observed frame. They are the opening's and
    /// never change in a game.
    ///
    /// # Errors
    /// Refuses restricted credentials and the founding boundary (`TickAbsent`), a frame that is no longer the
    /// committed one (`SourceChanged`), a campaign of one state (`ScenarioMismatch`), and an opening whose
    /// groups do not hold each county once (`InvalidProjection`).
    pub fn county_books_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        foundation: &str,
        tick_hash: &str,
    ) -> Result<CountyBooks, ObserverEconomyError> {
        self.with_statement_source(campaign, tick, |transaction, expected| {
            let frame = (campaign, tick, foundation, tick_hash);
            let (_, hash) = class_graph::authenticated_period(transaction, frame, expected)?;
            Ok((of_opening(expected)?, Some(hash)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn county(code: &str) -> CountyGeoid {
        CountyGeoid::try_from(code).expect("a county")
    }

    #[test]
    fn a_place_names_every_county_whose_figures_it_holds() {
        let rows = [
            ("26163", "26163"),
            ("26147", "26125"),
            ("26125", "26125"),
            ("26099", "26125"),
        ];
        let books = CountyBooks::of(rows.map(|(a, b)| (county(a), county(b)))).expect("the books");
        assert_eq!(books.place_of(county("26099")), Some(county("26125")));
        assert_eq!(
            books.counties(county("26125")),
            ["26099", "26125", "26147"].map(county)
        );
        assert_eq!(books.counties(county("26163")), [county("26163")]);
        assert_eq!(books.counties(county("26099")), []);
        assert_eq!(books.place_of(county("06037")), None);
    }

    #[test]
    fn a_county_in_two_places_is_refused() {
        let rows = [("26163", "26163"), ("26163", "26125")];
        assert_eq!(
            CountyBooks::of(rows.map(|(a, b)| (county(a), county(b)))),
            None
        );
    }
}
