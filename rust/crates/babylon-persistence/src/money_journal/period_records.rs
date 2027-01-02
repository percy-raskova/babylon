//! Every row that the records of one closed period store, worked out from its world and holding none of it (ADR465).
use super::company_books::CompanyPublication;
use super::share_prices::ShareRecords;
use super::{model, JournalError, JournalFounding, LaborFacts, MoneyMovement};
use crate::economic_flows::{self, FlowAccount, Settlement};
use crate::identity::CampaignId;
use crate::recorded_labor::{RecordedLaborCheckpoint, RecordedLaborPeriod};
use crate::site_financial_statements::{self, SiteAccountingPeriod};
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};

/// The committed period that rows belong to.
#[derive(Clone)]
pub(crate) struct RecordedPeriod {
    pub(crate) campaign_id: CampaignId,
    pub(crate) identity: IdentifiedMaterialTick,
}

/// A period's world while it is at hand: what it opened on, what it closed on and what happened between.
pub(crate) struct ClosedWorld<'a> {
    pub(crate) period: RecordedPeriod,
    pub(crate) opening: &'a MaterialWorldRegister,
    pub(crate) closing: &'a MaterialWorldRegister,
    pub(crate) receipts: &'a MaterialTickReceipts,
}

/// The labor of a period, and where the next one goes on from.
pub(super) struct LaborPublication {
    pub(super) facts: LaborFacts,
    pub(super) checkpoint: RecordedLaborCheckpoint,
}

pub(crate) struct PeriodRecords {
    pub(super) period: RecordedPeriod,
    pub(super) accounts: Vec<FlowAccount>,
    pub(super) settlements: Vec<Settlement>,
    pub(super) movements: Vec<MoneyMovement>,
    pub(super) accounting: SiteAccountingPeriod,
    pub(super) labor: LaborPublication,
    pub(super) company: Option<CompanyPublication>,
    /// None in a world without a share market.
    pub(super) shares: Option<ShareRecords>,
}

impl PeriodRecords {
    /// # Errors
    /// Refuses a world of another period and books that don't balance.
    pub(super) fn of(
        founding: &JournalFounding,
        world: &ClosedWorld<'_>,
        labor: (&RecordedLaborPeriod, RecordedLaborCheckpoint),
        company: Option<CompanyPublication>,
    ) -> Result<Self, JournalError> {
        let ClosedWorld {
            period,
            opening,
            closing,
            receipts,
        } = world;
        if period.identity.resolve_tick() != receipts.resolve_tick {
            return Err(JournalError::SourceChanged);
        }
        let (accounts, settlements) =
            economic_flows::settle(receipts, &founding.accounts, opening, closing)
                .map_err(|_| JournalError::Projection)?;
        let (report, checkpoint) = labor;
        let accounting =
            site_financial_statements::project_period(opening.state(), closing.state(), receipts)
                .map_err(|_| JournalError::Projection)?;
        Ok(Self {
            shares: ShareRecords::of(
                founding.shares.as_ref(),
                world,
                &accounts,
                accounting.statements.as_deref().unwrap_or_default(),
            )?,
            period: period.clone(),
            accounts,
            settlements,
            movements: model::movements(&receipts.money_transfers)?,
            accounting,
            labor: LaborPublication {
                facts: founding.labor(report)?,
                checkpoint,
            },
            company,
        })
    }
}
