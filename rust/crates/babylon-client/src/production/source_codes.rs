//! Lazy source codes for a selected workplace disclosed by its own national QCEW cohort.
use super::{
    accounting, navigation, ProductionNavigation, ProductionObservation, ProductionReadingSection,
};
use crate::errand::Errand;
use crate::navigation::{Navigation, NavigationSnapshot};
use crate::observer_io::ObservationCache;
use crate::selection::Selection;
use babylon_material_circuit::SiteId;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{ObserverEconomyError, ObserverEconomyReader};
use bevy::prelude::*;

#[derive(Clone, PartialEq, Eq)]
struct Wanted {
    campaign: CampaignId,
    foundation: String,
    site: SiteId,
}

impl Wanted {
    fn current(
        observed: &ProductionObservation,
        navigation: &ProductionNavigation,
        selected: &Selection,
        position: NavigationSnapshot,
    ) -> Option<Self> {
        if navigation.reading_section != ProductionReadingSection::Sources
            || !accounting::authorized(&observed.state)
        {
            return None;
        }
        let frame = observed.frame.for_session(&observed.state)?;
        let snapshot = frame.production.as_ref()?;
        let site = selected.site()?;
        if !navigation::readings_panel_visible(position, Some(snapshot))
            || !snapshot
                .national_observed_contexts
                .iter()
                .any(|r| r.site_id == site)
        {
            return None;
        }
        Some(Self {
            campaign: observed.state.campaign,
            foundation: frame.foundation_digest.clone(),
            site: SiteId::from_bytes(crate::cli::identity_bytes(site)?),
        })
    }
}

type Reading = Result<Vec<String>, ObserverEconomyError>;

#[derive(Resource, Default)]
pub(crate) struct Codes {
    wanted: Option<Wanted>,
    text: Option<String>,
    errand: Errand<Wanted, Reading>,
}

impl Codes {
    pub(super) fn text(&self) -> Option<&str> {
        self.wanted.as_ref().map(|_| {
            self.text
                .as_deref()
                .unwrap_or("Reading cohort NAICS codes…")
        })
    }
}

pub(super) fn update(
    observed: ProductionObservation,
    navigation: Res<ProductionNavigation>,
    selected: Res<Selection>,
    position: Navigation,
    cache: Option<Res<ObservationCache>>,
    mut codes: ResMut<Codes>,
) {
    let wanted = Wanted::current(&observed, &navigation, &selected, position.snapshot());
    if codes.wanted != wanted {
        codes.wanted = wanted;
        codes.text = None;
    }
    if let Some((asked, result)) = codes.bypass_change_detection().errand.back() {
        if codes.wanted.as_ref() == Some(&asked) {
            codes.text = Some(match result {
                Ok(codes) => format!("Source members · NAICS {}", codes.join(", ")),
                Err(reason) => format!("Cohort NAICS codes unavailable ({reason})."),
            });
        }
    }
    if codes.errand.is_out() {
        return;
    }
    let Some(key) = codes
        .wanted
        .as_ref()
        .filter(|_| codes.text.is_none())
        .cloned()
    else {
        return;
    };
    let reader = cache.as_deref().and_then(ObservationCache::full_reader);
    codes.errand.send(&key, |key| {
        let reader = reader.map_or_else(ObserverEconomyReader::from_observer_env, Ok)?;
        reader.site_source_member_codes(key.campaign, &key.foundation, key.site)
    });
}
