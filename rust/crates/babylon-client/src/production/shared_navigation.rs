//! Production presentation restored only through the currently admitted snapshot.

use babylon_persistence::production_observation::ProductionSnapshot;

use super::{
    navigation, ProductionCommand, ProductionNavigation, ProductionPage, ProductionReadingSection,
};
use crate::navigation::Reach;
use crate::observer::ObserverSession;
use crate::selection::Selection;
use crate::visit_history::Panel;

/// Selection and reading parameters; deliberately excludes local history and observations. The
/// county is the visit's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProductionRoute {
    site: Option<String>,
    process: Option<String>,
    county_panel: Panel,
    cohort_page: usize,
    relationship_page: usize,
    competitor_page: usize,
    flat: bool,
    details: Panel,
    reading: ProductionReadingSection,
}

impl ProductionNavigation {
    pub(crate) fn navigation_route(&self, selected: &Selection, readings: bool) -> ProductionRoute {
        ProductionRoute {
            site: selected.site().map(str::to_owned),
            process: self.selected_process.clone(),
            county_panel: Panel::showing(self.county_open),
            cohort_page: self.cohort_page,
            relationship_page: self.relationship_page,
            competitor_page: self.competitor_page,
            flat: self.flat,
            details: Panel::showing(readings),
            reading: self.reading_section,
        }
    }

    /// Returns a refusal for a vanished subject, leaving a stable county parent. The player
    /// already stands in the county of the visit.
    pub(crate) fn restore_navigation(
        &mut self,
        route: &ProductionRoute,
        selected: &mut Selection,
        snapshot: Option<&ProductionSnapshot>,
        session: &ObserverSession,
        reach: &mut Reach,
    ) -> Option<&'static str> {
        self.county_open = route.county_panel.is_open();
        self.flat = route.flat;
        self.reading_section = route.reading;
        self.cohort_page = route.cohort_page;
        self.relationship_page = route.relationship_page;
        self.competitor_page = route.competitor_page;
        if route.details.is_open() {
            reach.open_readings();
        } else {
            reach.close_readings();
        }
        self.selected_process.clone_from(&route.process);
        let site = snapshot.and_then(|snapshot| {
            snapshot
                .sites
                .iter()
                .find(|site| route.site.as_ref() == Some(&site.id))
        });
        match site {
            Some(site) => navigation::pick_site(&site.id, selected, snapshot),
            None if selected.site().is_some() => selected.let_go(),
            None => {}
        }
        self.begun_in = selected.county();
        if route.site.is_some() && site.is_none() {
            self.selected_process = None;
            self.county_open = true;
            reach.close_readings();
            self.relationship_page = 0;
            self.competitor_page = 0;
            return Some("That work relationship is unavailable. Returned to the county view.");
        }
        if route.process.is_some()
            && !site.is_some_and(|site| {
                site.processes
                    .iter()
                    .any(|process| route.process.as_ref() == Some(&process.id))
            })
        {
            self.selected_process = None;
            reach.close_readings();
            return Some("That process is unavailable. Returned to the work relationship.");
        }
        let mut missing_page = false;
        for (kind, page) in [
            (ProductionPage::Cohorts, self.cohort_page),
            (ProductionPage::Relationships, self.relationship_page),
            (ProductionPage::Competitors, self.competitor_page),
        ] {
            if page > 0
                && !navigation::command_enabled(
                    &ProductionCommand::Page {
                        kind,
                        page,
                        context: session.context(),
                    },
                    snapshot,
                    self,
                    selected,
                    session,
                    reach.shows_readings(),
                )
            {
                match kind {
                    ProductionPage::Cohorts => self.cohort_page = 0,
                    ProductionPage::Relationships => self.relationship_page = 0,
                    ProductionPage::Competitors => self.competitor_page = 0,
                }
                missing_page = true;
            }
        }
        if missing_page {
            return Some("That reading page is unavailable. Returned to its first page.");
        }
        None
    }
}
