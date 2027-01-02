//! The one thing the player picked, which every screen reads and writes (ADR570, UI-08).
//!
//! A screen keeps no choice of its own. It draws what the selection becomes on it: a county is the
//! land on the map, a factory yard in Production and a gate among the ties. So what is picked on
//! one screen is picked on all of them.
//!
//! A thing is named by its game identity, never by its row in a file or its place in a list.

use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_persistence::money_journal::ShareLineKind;
use bevy::prelude::*;

use crate::atlas::{County, CountyAtlas};
use crate::class_graph::read;

/// A thing in the game that isn't a county.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    /// A workplace, by the identity the reader gives it.
    Site(String),
    /// A group of households, by the identity that every book pays it under.
    Group(FinalDemandPrincipalId),
    /// The player's own organization.
    Organization,
    /// A country or a group of countries abroad. It is in no county.
    Region(ForeignCounterpart),
}

/// What the player picked: where they stand, a thing there, and who that thing is seen with.
///
/// A thing is in one place, so standing in another county lets go of it. A thing abroad is in no
/// county, and the player who picks it stands in none.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    county: Option<CountyGeoid>,
    thing: Option<Thing>,
    /// The other end of one of the thing's ties: the household a workplace sold to, or the group that
    /// another group is tied to. It is never picked without the thing.
    other_end: Option<FinalDemandPrincipalId>,
    /// The company the player follows, or the plants abroad that owners here hold. It stands in many
    /// places at once, so it stays picked wherever the player goes.
    company: Option<ShareLineKind>,
}

impl Selection {
    /// The county the player stands in: the one they picked, or the one that what they picked is in.
    #[must_use]
    pub const fn county(&self) -> Option<CountyGeoid> {
        self.county
    }

    /// The county the player looks into: the one they stand in, or the organization's own when they
    /// stand in none.
    pub(crate) fn place(&self) -> CountyGeoid {
        self.county.unwrap_or_else(read::wayne)
    }

    /// Stands in `county`, or in none. What was picked in another county is let go.
    pub fn stand_in(&mut self, county: Option<CountyGeoid>) {
        if self.county != county {
            self.let_go();
        }
        self.county = county;
    }

    /// Picks `thing`, which is in the county `at`, or in none when it is abroad.
    pub fn pick(&mut self, thing: Thing, at: Option<CountyGeoid>) {
        // The plants abroad that the player followed are those of one region, so another region takes their place.
        if let (Thing::Region(region), Some(ShareLineKind::PlantsAbroad(followed))) =
            (&thing, self.company)
        {
            if followed != *region {
                self.company = None;
            }
        }
        let thing = Some(thing);
        if self.thing != thing {
            self.other_end = None;
        }
        self.thing = thing;
        self.county = at;
    }

    /// Lets go of the thing and of its other end, and stays in the county.
    pub fn let_go(&mut self) {
        self.thing = None;
        self.other_end = None;
    }

    /// What is picked, where that isn't a place or a company.
    #[must_use]
    pub const fn thing(&self) -> Option<&Thing> {
        self.thing.as_ref()
    }

    /// The picked workplace.
    #[must_use]
    pub fn site(&self) -> Option<&str> {
        match self.thing.as_ref()? {
            Thing::Site(id) => Some(id),
            Thing::Group(_) | Thing::Organization | Thing::Region(_) => None,
        }
    }

    /// The picked group of households.
    #[must_use]
    pub const fn group(&self) -> Option<FinalDemandPrincipalId> {
        match self.thing {
            Some(Thing::Group(home)) => Some(home),
            Some(Thing::Site(_) | Thing::Organization | Thing::Region(_)) | None => None,
        }
    }

    /// The picked region abroad.
    #[must_use]
    pub const fn region(&self) -> Option<ForeignCounterpart> {
        match self.thing {
            Some(Thing::Region(region)) => Some(region),
            Some(Thing::Site(_) | Thing::Organization | Thing::Group(_)) | None => None,
        }
    }

    /// Picks a region abroad. The player who looks at one stands in no county.
    pub fn pick_region(&mut self, region: ForeignCounterpart) {
        self.pick(Thing::Region(region), None);
    }

    /// Whether the workplace `id` is the picked one.
    #[must_use]
    pub fn is_site(&self, id: &str) -> bool {
        self.site() == Some(id)
    }

    /// The household whose purchases at the picked workplace are open.
    #[must_use]
    pub fn household(&self) -> Option<FinalDemandPrincipalId> {
        self.other_end.filter(|_| self.site().is_some())
    }

    /// The two groups whose tie is open: the picked one, and the one it is tied to.
    #[must_use]
    pub fn tied(&self) -> Option<[FinalDemandPrincipalId; 2]> {
        Some([self.group()?, self.other_end?])
    }

    /// Follows a tie of the picked thing to `other`: the picked workplace's sales to a household, or what the picked
    /// group has with another. Nothing else has ties, and no group is tied to itself.
    pub fn follow(&mut self, other: FinalDemandPrincipalId) {
        let has_ties = self.site().is_some() || self.group().is_some_and(|group| group != other);
        self.other_end = has_ties.then_some(other);
    }

    /// Comes back from the other end of a tie to the thing. Says whether there was one to leave.
    pub const fn unfollow(&mut self) -> bool {
        self.other_end.take().is_some()
    }

    /// The company the player follows.
    #[must_use]
    pub const fn company(&self) -> Option<ShareLineKind> {
        self.company
    }

    /// Follows `company`, or none.
    pub const fn pick_company(&mut self, company: Option<ShareLineKind>) {
        self.company = company;
    }

    /// Whether the player stands in `county`.
    #[must_use]
    pub fn is_in(&self, county: CountyGeoid) -> bool {
        self.county == Some(county)
    }

    /// The row of the county in the atlas. `None` where the atlas doesn't draw it.
    pub(crate) fn row(&self, atlas: &CountyAtlas) -> Option<usize> {
        atlas.index_of_fips(self.county?.as_str())
    }

    /// The county as the atlas draws it.
    pub(crate) fn drawn<'a>(&self, atlas: &'a CountyAtlas) -> Option<County<'a>> {
        drawn(atlas, self.county?)
    }
}

/// `county` as the atlas draws it.
pub(crate) fn drawn(atlas: &CountyAtlas, county: CountyGeoid) -> Option<County<'_>> {
    atlas.county(atlas.index_of_fips(county.as_str())?)
}

/// The short name of `county`, as every picture writes it. A county that the map lacks goes by its number.
pub(crate) fn name(atlas: Option<&CountyAtlas>, county: CountyGeoid) -> String {
    atlas.and_then(|atlas| drawn(atlas, county)).map_or_else(
        || format!("County {}", county.as_str()),
        |county| county.name.to_owned(),
    )
}

/// The identity of an atlas row.
pub(crate) fn county_at(atlas: &CountyAtlas, row: usize) -> Option<CountyGeoid> {
    CountyGeoid::try_from(atlas.county(row)?.fips).ok()
}

/// Test support: a player who stands somewhere, and the counties the fixtures stand them in.
#[cfg(test)]
pub(crate) mod support {
    use super::{CountyGeoid, Selection, Thing};

    impl Selection {
        pub(crate) fn of_county(county: Option<CountyGeoid>) -> Self {
            Self {
                county,
                ..Self::default()
            }
        }

        /// A player at the workplace `id`, where they stand.
        pub(crate) fn of_site(id: &str) -> Self {
            let mut selection = Self::default();
            selection.pick_here(id);
            selection
        }

        /// Picks the workplace `id` in the county the player already stands in.
        pub(crate) fn pick_here(&mut self, id: &str) {
            self.pick(Thing::Site(id.to_owned()), self.county);
        }
    }

    pub(crate) fn county(code: &str) -> CountyGeoid {
        code.parse().expect("the authored code names a county")
    }

    pub(crate) fn macomb() -> CountyGeoid {
        county("26099")
    }

    pub(crate) fn washtenaw() -> CountyGeoid {
        county("26161")
    }
}

#[cfg(test)]
mod tests {
    use super::support;
    use super::{FinalDemandPrincipalId, ForeignCounterpart, Selection, ShareLineKind, Thing};

    fn household() -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([7; 32])
    }

    /// At the mill in Macomb, with the receipt of a household it sold to open.
    fn at_the_mill() -> Selection {
        let mut selection = Selection::default();
        selection.pick(Thing::Site("mill".to_owned()), Some(support::macomb()));
        selection.follow(household());
        selection
    }

    #[test]
    fn picking_a_workplace_stands_the_player_in_its_county() {
        let selection = at_the_mill();
        assert_eq!(selection.county(), Some(support::macomb()));
        assert!(selection.is_site("mill") && !selection.is_site("bakery"));
        assert_eq!(selection.household(), Some(household()));
    }

    #[test]
    fn a_company_stays_picked_from_place_to_place() {
        let mut selection = at_the_mill();
        let company = Some(ShareLineKind::Company([3; 32]));
        selection.pick_company(company);
        selection.stand_in(Some(support::washtenaw()));
        assert_eq!((selection.company(), selection.site()), (company, None));
        selection.pick(Thing::Site("bakery".to_owned()), None);
        assert_eq!(selection.company(), company);
    }

    #[test]
    fn standing_in_another_county_lets_go_of_the_workplace_and_its_household() {
        for elsewhere in [Some(support::washtenaw()), None] {
            let mut selection = at_the_mill();
            selection.stand_in(elsewhere);
            assert_eq!(selection, Selection::of_county(elsewhere));
        }
    }

    #[test]
    fn standing_in_the_same_county_keeps_them() {
        let mut selection = at_the_mill();
        selection.stand_in(Some(support::county("26099")));
        assert_eq!(selection, at_the_mill());
    }

    #[test]
    fn a_household_belongs_to_the_workplace_that_sold_to_it() {
        let mut selection = at_the_mill();
        selection.pick(Thing::Site("mill".to_owned()), Some(support::macomb()));
        assert_eq!(selection.household(), Some(household()), "the same mill");
        selection.pick(Thing::Site("bakery".to_owned()), Some(support::macomb()));
        assert_eq!(selection.household(), None, "another workplace");
        selection.let_go();
        selection.follow(household());
        assert_eq!(selection.household(), None, "no workplace to follow from");
    }

    #[test]
    fn a_tie_between_two_groups_belongs_to_the_picked_one() {
        let [one, other] = [1, 2].map(|id| FinalDemandPrincipalId::from_bytes([id; 32]));
        let mut selection = at_the_mill();
        selection.pick(Thing::Group(one), Some(support::macomb()));
        assert_eq!((selection.site(), selection.group()), (None, Some(one)));
        assert_eq!(selection.tied(), None);
        selection.follow(one);
        assert_eq!(selection.tied(), None, "no group is tied to itself");
        selection.follow(other);
        assert_eq!(selection.tied(), Some([one, other]));
        assert_eq!(selection.household(), None, "nobody bought anything");
        selection.pick(Thing::Organization, Some(support::macomb()));
        selection.follow(other);
        assert_eq!(selection.tied(), None);
    }

    #[test]
    fn coming_back_goes_one_step_at_a_time() {
        let mut selection = at_the_mill();
        assert!(selection.unfollow());
        assert!(!selection.unfollow());
        assert!(selection.is_site("mill"));
        selection.let_go();
        assert_eq!(selection, Selection::of_county(Some(support::macomb())));
    }

    #[test]
    fn a_region_abroad_stays_picked_until_the_player_stands_in_a_county() {
        let mut selection = at_the_mill();
        let company = Some(ShareLineKind::Company([3; 32]));
        selection.pick_company(company);
        selection.pick_region(ForeignCounterpart::India);
        assert_eq!(selection.region(), Some(ForeignCounterpart::India));
        assert_eq!((selection.county(), selection.site()), (None, None));
        assert_eq!(selection.company(), company, "followed from there too");
        selection.follow(household());
        assert_eq!((selection.tied(), selection.household()), (None, None));
        selection.stand_in(None);
        assert_eq!(selection.region(), Some(ForeignCounterpart::India));
        selection.stand_in(Some(support::macomb()));
        assert_eq!(selection.region(), None);
    }

    #[test]
    fn another_region_takes_the_place_of_the_plants_that_were_followed() {
        let mut selection = Selection::default();
        let plants = Some(ShareLineKind::PlantsAbroad(ForeignCounterpart::India));
        selection.pick_company(plants);
        selection.pick_region(ForeignCounterpart::India);
        assert_eq!(selection.company(), plants);
        selection.pick_region(ForeignCounterpart::Mexico);
        assert_eq!(selection.company(), None);
    }

    #[test]
    fn a_workplace_abroad_is_in_no_county() {
        let mut selection = at_the_mill();
        selection.pick(Thing::Site("abroad".to_owned()), None);
        assert_eq!(selection.county(), None);
        selection.stand_in(None);
        assert!(selection.is_site("abroad"), "the player didn't move");
    }
}
