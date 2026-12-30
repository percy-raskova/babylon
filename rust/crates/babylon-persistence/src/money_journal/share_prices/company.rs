//! What stands behind a company's price: its plants, whose profits sum to its own, and its owners by place.
use super::read::{self, Snapshot};
use super::ShareLineKind;
use crate::identity::CampaignId;
use crate::money_journal::{storage, JournalError};
use crate::observer_reader::ObserverEconomyReader;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use postgres::types::ToSql;
use postgres::Row;

const PLANTS: &str = "
    SELECT m.site_id, a.location_key, s.income_sales_micros::text AS sales, s.net_income_micros::text AS profit,
        s.closing_total_equity_micros::text AS books
    FROM public.v_observer_economic_company_member_v1 m
    JOIN public.v_observer_site_statement_v1 s ON (s.campaign_id,s.site_id)=(m.campaign_id,m.site_id)
    JOIN public.v_observer_economic_flow_account_v1 a
        ON a.account_kind='site_cash' AND (a.campaign_id,a.account_id)=(m.campaign_id,m.site_id)
    WHERE m.campaign_id=$1 AND s.resolve_tick=$2 AND m.company_id=$3 ORDER BY m.site_id";

const COMPANY: &str = "
    SELECT company_id FROM public.v_observer_economic_company_member_v1 WHERE campaign_id=$1 AND site_id=$2";

const PRICE: &str = "
    SELECT price_micros::text AS price FROM public.v_share_line_v1
    WHERE campaign_id=$1 AND resolve_tick=$2 AND kind='company' AND line_id=$3";

const OWNERS: &str = "
    SELECT a.location_key, sum(c.weight)::text AS weight, count(*) AS holders
    FROM public.v_observer_economic_company_claim_v1 c
    JOIN public.v_observer_economic_flow_account_v1 a
        ON (a.campaign_id,a.account_kind,a.account_id)=(c.campaign_id,c.beneficiary_kind,c.beneficiary_id)
    WHERE c.campaign_id=$1 AND c.company_id=$2 AND c.weight>0 GROUP BY a.location_key ORDER BY sum(c.weight) DESC, a.location_key";

/// One plant of a company in a period, in millionths of a dollar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanyPlant {
    pub site_id: [u8; 32],
    pub place: EconomicLocation,
    pub sales: i128,
    /// What it made. The profits of all of a company's plants sum to the company's, `ShareQuote::profit`.
    pub profit: i128,
    /// What it owns less what it owes.
    pub books: i128,
    /// Its part of what the company's shares cost, by its books. The parts sum to the price.
    pub price: i128,
}

/// The owners of a company who live in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanyOwners {
    pub place: EconomicLocation,
    /// Their part of the company, over the parts of all its owners together.
    pub weight: u128,
    /// The groups of households that hold it.
    pub groups: u64,
}

fn blob(row: &Row, column: &str) -> Result<[u8; 32], JournalError> {
    read::cell::<&[u8]>(row, column)?
        .try_into()
        .map_err(|_| JournalError::Projection)
}

impl Snapshot<'_> {
    fn of_company(&mut self, sql: &str, company: &[u8]) -> Result<Vec<Row>, JournalError> {
        let period = self.period;
        let dated: [&(dyn ToSql + Sync); 3] = [self.campaign.as_uuid(), &period, &company];
        self.tx
            .query(sql, &dated)
            .map_err(|_| JournalError::Database)
    }

    fn plants(&mut self, company: &[u8]) -> Result<Vec<CompanyPlant>, JournalError> {
        let rows = self.of_company(PLANTS, company)?;
        let price = match self.of_company(PRICE, company)?.first() {
            Some(row) => read::amount(row, "price")?,
            None => return Err(JournalError::Projection),
        };
        let books = rows
            .iter()
            .map(|row| read::amount(row, "books").map(Currency::from_micro_units))
            .collect::<Result<Vec<_>, _>>()?;
        let prices =
            babylon_material_circuit::price_over_plants(Currency::from_micro_units(price), &books)
                .map_err(|_| JournalError::Range)?;
        rows.iter()
            .zip(prices)
            .map(|(row, price)| {
                Ok(CompanyPlant {
                    site_id: blob(row, "site_id")?,
                    place: read::place(read::cell(row, "location_key")?)?,
                    sales: read::amount(row, "sales")?,
                    profit: read::amount(row, "profit")?,
                    books: read::amount(row, "books")?,
                    price: price.micro_units(),
                })
            })
            .collect()
    }
}

impl ObserverEconomyReader {
    /// The plants of a company in a closed period, in the order of their ids, if the period still is the installed
    /// frame's; empty in a world without a share market and for plants abroad.
    /// # Errors
    /// Refuses non-observer credentials, and what [`Self::share_market_for_frame`] refuses.
    pub fn company_plants_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
        line: ShareLineKind,
    ) -> Result<Vec<CompanyPlant>, JournalError> {
        let ShareLineKind::Company(company) = line else {
            return Ok(Vec::new());
        };
        let client = storage::open_observer(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, _| {
            snapshot.plants(&company)
        })
        .map(Option::unwrap_or_default)
    }

    /// The company that a workplace is a plant of in a closed period, if the period still is the installed frame's;
    /// `None` for one that no company holds, as a school is, and in a world without a share market.
    /// # Errors
    /// Refuses non-observer credentials, and what [`Self::share_market_for_frame`] refuses.
    pub fn company_of_plant_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
        site: &[u8; 32],
    ) -> Result<Option<ShareLineKind>, JournalError> {
        let client = storage::open_observer(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, _| {
            let campaign = snapshot.campaign;
            snapshot
                .tx
                .query_opt(COMPANY, &[campaign.as_uuid(), &site.as_slice()])
                .map_err(|_| JournalError::Database)?
                .map(|row| blob(&row, "company_id").map(ShareLineKind::Company))
                .transpose()
        })
        .map(Option::flatten)
    }

    /// The owners of a company by the place where they live, the largest part first, if the period still is the
    /// installed frame's; empty in a world without a share market and for plants abroad. Nobody sells shares yet, so
    /// they are the owners of the opening.
    /// # Errors
    /// Refuses non-observer credentials, and what [`Self::share_market_for_frame`] refuses.
    pub fn company_owners_for_frame(
        &self,
        campaign: CampaignId,
        period: u64,
        frame: (&str, &str),
        line: ShareLineKind,
    ) -> Result<Vec<CompanyOwners>, JournalError> {
        let ShareLineKind::Company(company) = line else {
            return Ok(Vec::new());
        };
        let client = storage::open_observer(self);
        Self::in_share_market(client, (campaign, period), frame, |snapshot, _| {
            let campaign = snapshot.campaign;
            snapshot
                .tx
                .query(OWNERS, &[campaign.as_uuid(), &company.as_slice()])
                .map_err(|_| JournalError::Database)?
                .iter()
                .map(|row| {
                    Ok(CompanyOwners {
                        place: read::place(read::cell(row, "location_key")?)?,
                        weight: read::cell::<&str>(row, "weight")?
                            .parse()
                            .map_err(|_| JournalError::Projection)?,
                        groups: super::read::count(row, "holders")?,
                    })
                })
                .collect()
        })
        .map(Option::unwrap_or_default)
    }
}
