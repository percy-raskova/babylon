//! What the records of every period read of their campaign's founding, and no more of it (ADR465).
use super::{JournalError, LaborFacts};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::economic_content::EconomicContentAdmission;
use crate::economic_flows::FoundingAccounts;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::national_economy::companies::{CompanyCapture, CompanyFinances};
use crate::recorded_labor::{LaborId, RecordedLaborPeriod};
use babylon_material_circuit::{MaterialCatalog, ShareMarketTerms, SiteId};
use babylon_tick::material_world::MaterialWorldRegister;
use std::collections::BTreeMap;

/// The founding as the records read it: small enough to keep beside a game, where the whole of it is not.
#[derive(Clone)]
pub(crate) struct JournalFounding {
    pub(super) digest: [u8; 32],
    pub(super) accounts: FoundingAccounts,
    /// The workplace of each process.
    pub(super) processes: BTreeMap<LaborId, LaborId>,
    /// All admitted sites in order, including those without stock.
    pub(super) sites: Vec<SiteId>,
    pub(super) companies: Option<CompanyDirectory>,
    /// None in a world without a share market.
    pub(super) shares: Option<ShareMarketTerms>,
}

/// The founding's companies, who their members are and who first owned them.
#[derive(Clone)]
pub(super) struct CompanyDirectory {
    pub(super) roster: CompanyCapture,
    pub(super) finances: CompanyFinances,
}

impl JournalFounding {
    /// # Errors
    /// Refuses a founding without its economic catalog, or whose companies lack their accounts.
    pub(crate) fn of(foundation: &EconomicContentAdmission) -> Result<Self, JournalError> {
        Self::before_play(foundation.foundation())
    }

    /// The same from a founding that a game is about to be played from.
    /// # Errors
    /// Refuses what [`Self::of`] refuses.
    pub(crate) fn before_play(
        foundation: &MaterialRuntimeFoundation,
    ) -> Result<Self, JournalError> {
        Self::of_parts(
            foundation
                .graph_foundation()
                .content_bundle()
                .economic_catalog()
                .ok_or(JournalError::Projection)?,
            foundation.material_catalog(),
            &foundation.register,
            foundation.digest(),
        )
    }

    fn of_parts(
        capture: &CapturedEconomicCatalog,
        catalog: &MaterialCatalog,
        opening: &MaterialWorldRegister,
        digest: [u8; 32],
    ) -> Result<Self, JournalError> {
        let companies = match (
            capture.national_companies(),
            capture.national_company_finances(),
        ) {
            (Some(roster), Some(finances)) => Some(CompanyDirectory {
                roster: roster.clone(),
                finances: finances.clone(),
            }),
            (None, None) => None,
            _ => return Err(JournalError::Projection),
        };
        let mut sites: Vec<_> = capture.opening().sites.iter().map(|s| s.site_id).collect();
        sites.sort_unstable();
        Ok(Self {
            digest,
            accounts: FoundingAccounts::of_parts(capture, opening)
                .map_err(|_| JournalError::Projection)?,
            processes: catalog
                .process_outputs
                .iter()
                .map(|r| {
                    (
                        LaborId(r.process_id.as_bytes()),
                        LaborId(r.site_id.as_bytes()),
                    )
                })
                .collect(),
            sites,
            companies,
            shares: catalog
                .market_clearing
                .as_ref()
                .and_then(|policy| policy.share_market.clone()),
        })
    }

    /// The labor of a period as the records store it.
    /// # Errors
    /// Refuses work at a place the founding doesn't know.
    pub(crate) fn labor(&self, report: &RecordedLaborPeriod) -> Result<LaborFacts, JournalError> {
        LaborFacts::from_report(self, report)
    }
}
