//! The county's government in god mode (ADR364; elections and government design F.3 steps 6 and
//! 14, G.3) at a committed frame: the full page, read from the register the frame closed with
//! under the terms the campaign captured. Nothing is stored and no SQL is added.
use super::{ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor};
use crate::identity::CampaignId;
use crate::national_economy::government::{
    self, CountyGovernmentPage, GovernmentPageError, GovernmentReader,
};
use crate::organizer_runtime::{county_debt, county_review};

impl ObserverEconomyReader {
    /// Read the county's government page at a committed close, in god mode: every count whole
    /// with its household rows, both the primary's and the general's, and the county's ledger.
    /// None where the game holds no county government.
    /// # Errors
    /// Refuses restricted credentials, absent periods, a changed source, and a page the frame
    /// cannot build (`ObserverEconomyError::Government`).
    pub fn county_government(
        &self,
        campaign: CampaignId,
        period: u64,
    ) -> Result<Option<CountyGovernmentPage>, ObserverEconomyError> {
        self.with_committed_receipts(campaign, period, &mut None, |cursor, _, source| {
            cursor.county_government_for_frame(
                campaign,
                period,
                source.identity.foundation_digest(),
                *source.identity.tick_content_hash().as_bytes(),
            )
        })
    }
}

impl ObserverMaterialCursor {
    /// Read the county's government page in god mode from the full-observer frame already on
    /// screen: the state its close committed, so a played game and a reopened one read the same
    /// page. None where the game holds no county government.
    /// # Errors
    /// Refuses a changed frame, terms the captured source cannot give (`InvalidProjection`) and a
    /// page the frame cannot build (`ObserverEconomyError::Government`).
    pub fn county_government_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CountyGovernmentPage>, ObserverEconomyError> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        let Some(terms) = admission
            .economic_catalog()
            .initial_county_government()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?
        else {
            return Ok(None);
        };
        let mut page = government::read_page(
            admission.foundation().material_catalog(),
            &close.register,
            &terms,
            &GovernmentReader::Full,
        )
        .map_err(ObserverEconomyError::Government)?;
        if let Some(page) = &mut page {
            let payments = county_debt::payments(&close.register, &close.receipts)
                .map_err(|_| ObserverEconomyError::Government(GovernmentPageError::Ledger))?;
            let spending = county_review::spending(&close.register, &close.receipts)
                .map_err(|_| ObserverEconomyError::Government(GovernmentPageError::Ledger))?;
            county_debt::disclose_page(page, payments, spending.as_ref());
        }
        Ok(page)
    }
}
