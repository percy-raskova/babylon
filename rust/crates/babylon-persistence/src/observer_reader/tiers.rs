//! God-mode tier pages (ADR347 A.4) at a committed frame: the material state the frame closed
//! with, read through the admission's tier index, and each tier's force (A.5) from the forces the
//! admission recomputed and City PD's register at the frame. Nothing is stored and no SQL is added.
use super::{ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor};
use crate::identity::CampaignId;
use crate::national_economy::laws::Jurisdiction;
use crate::national_economy::tiers::{self, TierForceSources, TierPage};

impl ObserverEconomyReader {
    /// Read one jurisdiction's tier page at a committed close, in god mode.
    /// # Errors
    /// Refuses restricted credentials, absent periods, a changed source, and a page the frame
    /// cannot build (`ObserverEconomyError::Tier`).
    pub fn tier_page(
        &self,
        campaign: CampaignId,
        period: u64,
        jurisdiction: Jurisdiction,
    ) -> Result<TierPage, ObserverEconomyError> {
        self.with_committed_receipts(campaign, period, &mut None, |cursor, _, source| {
            cursor.tier_page_for_frame(
                campaign,
                period,
                jurisdiction,
                source.identity.foundation_digest(),
                *source.identity.tick_content_hash().as_bytes(),
            )
        })
    }
}

impl ObserverMaterialCursor {
    /// Read one jurisdiction's tier page from the full-observer frame already on screen: the
    /// state its close committed, so a played game and a reopened one read the same page.
    /// # Errors
    /// Refuses a changed frame and a page the frame cannot build (`ObserverEconomyError::Tier`).
    pub fn tier_page_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        jurisdiction: Jurisdiction,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<TierPage, ObserverEconomyError> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        let index = admission.tier_index().map_err(ObserverEconomyError::Tier)?;
        let mut page = tiers::tier_page(index, close.register.state(), jurisdiction)
            .map_err(ObserverEconomyError::Tier)?;
        if let Some(pd) = close.register.city_pd() {
            let forces = admission.forces();
            page.force = tiers::tier_force(
                jurisdiction,
                &TierForceSources::of_city_pd(pd, forces, close.register.completed_tick()),
            );
        }
        Ok(page)
    }
}
