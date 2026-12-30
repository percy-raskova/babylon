//! Presentation scope comes from admitted county rows, never actor locations.
use std::collections::BTreeMap;

use babylon_kernel::geography::{CountyGeoid, CountyJurisdiction};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverCountyEconomy;

use bevy::prelude::*;

use super::{HoveredCounty, UsState};
use crate::atlas::CountyAtlas;
use crate::class_graph::read::wayne;
use crate::observer::ObserverSession;
use crate::observer::SessionPhase;
use crate::observer_ui::ObserverFrame;
use crate::selection::{self, Selection};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// Fixed geography remains visible while another period of the same campaign loads.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CountyMapScope {
    identity: Option<(CampaignId, String)>,
    counties: Vec<usize>,
    preferred: Option<CountyGeoid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MapScopeError {
    Empty,
    CountyOrder,
    NonDomestic(String),
    MissingAtlasCounty(String),
    AtlasIdentity,
    ChangedGeography,
}
impl std::fmt::Display for MapScopeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "Campaign map scope refused: {self:?}")
    }
}
impl std::error::Error for MapScopeError {}

impl CountyMapScope {
    #[cfg(test)]
    pub(crate) fn holding(counties: Vec<usize>) -> Self {
        Self {
            counties,
            ..Self::default()
        }
    }

    pub(crate) fn counties(&self) -> &[usize] {
        &self.counties
    }
    pub(crate) fn contains(&self, county: usize) -> bool {
        self.counties.binary_search(&county).is_ok()
    }
    /// The county after or before the selected one, among those of `state` when one is open and
    /// of the whole country when none is.
    pub(crate) fn adjacent(
        &self,
        atlas: &CountyAtlas,
        state: Option<UsState>,
        selected: Option<usize>,
        forward: bool,
    ) -> Option<usize> {
        let counties: Vec<usize> = self.counties_of(atlas, state).collect();
        if counties.is_empty() {
            return None;
        }
        let current = selected.and_then(|county| counties.binary_search(&county).ok());
        let next = current.map_or(0, |index| {
            if forward {
                (index + 1) % counties.len()
            } else {
                (index + counties.len() - 1) % counties.len()
            }
        });
        Some(counties[next])
    }
    /// The counties of one state, or of the whole country, in ascending order.
    pub(crate) fn counties_of<'a>(
        &'a self,
        atlas: &'a CountyAtlas,
        state: Option<UsState>,
    ) -> impl Iterator<Item = usize> + 'a {
        self.counties.iter().copied().filter(move |&index| {
            state.is_none_or(|state| atlas.county(index).is_some_and(|c| state.holds(c.fips)))
        })
    }
    fn reconcile(
        &mut self,
        session: &ObserverSession,
        frame: Option<&ObserverFrame>,
        atlas: &CountyAtlas,
        selected: &mut Selection,
        hovered: &mut HoveredCounty,
    ) -> Result<(), MapScopeError> {
        let identity = session
            .foundation_digest
            .as_ref()
            .map(|digest| (session.campaign, digest.clone()));
        if self.identity != identity {
            self.identity = identity;
            self.counties.clear();
            self.preferred = selected.county().or(self.preferred);
            selected.stand_in(None);
            hovered.0 = None;
        }
        if self.identity.is_none() {
            return Ok(());
        }
        let Some(frame) = frame.and_then(|frame| frame.for_session(session)) else {
            return Ok(());
        };
        let admitted = admit_counties(atlas, &frame.counties)?;
        if !self.counties.is_empty() && self.counties != admitted {
            return Err(MapScopeError::ChangedGeography);
        }
        if self.counties != admitted {
            self.counties = admitted;
            let holds = |county: &CountyGeoid| {
                atlas
                    .index_of_fips(county.as_str())
                    .is_some_and(|row| self.contains(row))
            };
            let first = self.counties.first().copied();
            let county = self
                .preferred
                .or(selected.county())
                .filter(holds)
                .or_else(|| Some(wayne()).filter(holds))
                .or_else(|| selection::county_at(atlas, first?));
            self.preferred = None;
            selected.stand_in(county);
            hovered.0 = None;
        }
        Ok(())
    }
}

fn admit_counties(
    atlas: &CountyAtlas,
    rows: &[ObserverCountyEconomy],
) -> Result<Vec<usize>, MapScopeError> {
    if rows.is_empty() {
        return Err(MapScopeError::Empty);
    }
    if rows
        .windows(2)
        .any(|pair| pair[0].county_geoid >= pair[1].county_geoid)
    {
        return Err(MapScopeError::CountyOrder);
    }
    let mut index = BTreeMap::new();
    for i in 0..atlas.len() {
        let county = atlas.county(i).ok_or(MapScopeError::AtlasIdentity)?;
        if index.insert(county.fips, i).is_some() {
            return Err(MapScopeError::AtlasIdentity);
        }
    }
    let mut admitted = Vec::with_capacity(rows.len());
    for row in rows {
        let county = CountyGeoid::try_from(row.county_geoid.as_str())
            .map_err(|_| MapScopeError::NonDomestic(row.county_geoid.clone()))?;
        if !matches!(
            county.jurisdiction(),
            CountyJurisdiction::State | CountyJurisdiction::DistrictOfColumbia
        ) {
            return Err(MapScopeError::NonDomestic(row.county_geoid.clone()));
        }
        admitted.push(
            *index
                .get(county.as_str())
                .ok_or_else(|| MapScopeError::MissingAtlasCounty(row.county_geoid.clone()))?,
        );
    }
    // Atlas lookup order is not an authority. Store ascending indices for selection.
    admitted.sort_unstable();
    Ok(admitted)
}

pub(super) fn sync_county_scope(
    atlas: Res<CountyAtlas>,
    frame: Option<Res<ObserverFrame>>,
    session: Option<ResMut<ObserverSession>>,
    mut scope: ResMut<CountyMapScope>,
    mut selected: ResMut<Selection>,
    mut hovered: ResMut<HoveredCounty>,
) {
    let Some(mut session) = session else { return };
    if !session.is_changed() && frame.as_ref().is_none_or(|frame| !frame.is_changed()) {
        return;
    }
    if session.phase == SessionPhase::Failed
        && frame.as_ref().is_none_or(|frame| !frame.is_changed())
    {
        return;
    }
    let mut next = scope.clone();
    if let Err(error) = next.reconcile(
        &session,
        frame.as_deref(),
        &atlas,
        &mut selected,
        &mut hovered,
    ) {
        next.counties.clear();
        selected.stand_in(None);
        hovered.0 = None;
        session.fail(error.to_string());
    }
    scope.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn atlas() -> CountyAtlas {
        CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("the authored literal parses as the declared type")
    }
    fn rows(ids: &[&str]) -> Vec<ObserverCountyEconomy> {
        ids.iter()
            .map(|id| ObserverCountyEconomy {
                county_geoid: (*id).to_owned(),
                annual_avg_estabs_count: None,
                annual_avg_emplvl: None,
                total_annual_wages: None,
                annual_avg_wkly_wage: None,
            })
            .collect()
    }
    #[test]
    fn scope_refuses_duplicate_missing_dependency_and_foreign_counties() {
        let atlas = atlas();
        assert_eq!(admit_counties(&atlas, &[]), Err(MapScopeError::Empty));
        assert_eq!(
            admit_counties(&atlas, &rows(&["01001", "01001"])),
            Err(MapScopeError::CountyOrder)
        );
        assert_eq!(
            admit_counties(&atlas, &rows(&["01003", "01001"])),
            Err(MapScopeError::CountyOrder)
        );
        assert_eq!(
            admit_counties(&atlas, &rows(&["01000"])),
            Err(MapScopeError::MissingAtlasCounty("01000".into()))
        );
        assert_eq!(
            admit_counties(&atlas, &rows(&["72001"])),
            Err(MapScopeError::NonDomestic("72001".into()))
        );
        assert_eq!(
            admit_counties(&atlas, &rows(&["CAN"])),
            Err(MapScopeError::NonDomestic("CAN".into()))
        );
    }
    #[test]
    fn keyboard_selection_wraps_only_within_the_installed_scope() {
        let atlas = atlas();
        let counties = admit_counties(&atlas, &rows(&["02013", "15005"]))
            .expect("the fixture admits the authored counties");
        let scope = CountyMapScope {
            counties: counties.clone(),
            ..default()
        };
        let next = |selected, forward| scope.adjacent(&atlas, None, selected, forward);
        assert_eq!(next(None, true), Some(counties[0]));
        assert_eq!(next(Some(counties[0]), false), Some(counties[1]));
        assert_eq!(next(Some(counties[1]), true), Some(counties[0]));
        assert!(!scope.contains(
            atlas
                .index_of_fips("26163")
                .expect("the fixture call `index_of_fips` succeeds for the authored inputs")
        ));
        assert_eq!(
            CountyMapScope::default().adjacent(&atlas, None, None, true),
            None
        );
    }
    #[test]
    fn keyboard_selection_stays_in_the_open_state() {
        let atlas = atlas();
        let counties = admit_counties(&atlas, &rows(&["26161", "26163", "39095"]))
            .expect("the fixture admits the authored counties");
        let scope = CountyMapScope {
            counties,
            ..default()
        };
        let at = |fips| atlas.index_of_fips(fips);
        let michigan = UsState::of_county("26163");
        let next = |selected| scope.adjacent(&atlas, michigan, selected, true);
        assert_eq!(next(at("26161")), at("26163"));
        assert_eq!(next(at("26163")), at("26161"));
        assert_eq!(
            next(at("39095")),
            at("26161"),
            "a county outside starts over"
        );
        assert_eq!(scope.counties_of(&atlas, michigan).count(), 2);
        assert_eq!(scope.counties_of(&atlas, None).count(), 3);
    }
}
