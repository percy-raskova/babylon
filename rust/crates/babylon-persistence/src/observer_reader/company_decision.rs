//! One company's evidence and the order its script gave, from one committed observer snapshot.
use super::{ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::national_economy::companies::CompanyKey;
use crate::observer_material::ClosedFrame;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::stable_state::StableGraphNodeF64Row;
use babylon_material_circuit::{CompanyId, CompanyPortfolioEvidence, SiteId};
use babylon_tick::company_graph;
use serde::ser::Error as _;
use serde::{Serialize, Serializer};
use serde_json::json;
use std::collections::BTreeMap;

/// A company's workplaces as a period closed, and the order its script gave for the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyDecisionReport {
    pub campaign: CampaignId,
    pub foundation_sha256: [u8; 32],
    pub tick_content_hash: [u8; 32],
    pub company_label: String,
    pub evidence: CompanyPortfolioEvidence,
    /// The least rate of profit of one period, in millionths, at which a workplace may buy machines.
    pub least_rate_ppm: u64,
}

/// Each company's order as the period's graph holds it, by the company's name in the scenario: the period it
/// was given in and its least rate.
#[derive(Clone, Default)]
pub(crate) struct CompanyOrders(BTreeMap<String, CompanyOrder>);
#[derive(Clone, Copy, Default)]
struct CompanyOrder {
    period: u64,
    least_rate_ppm: u64,
}
impl CompanyOrders {
    /// The orders among the fields of a period's nodes.
    ///
    /// # Errors
    /// Refuses a field that holds no whole number.
    pub(crate) fn read(rows: &[StableGraphNodeF64Row]) -> Result<Self, ObserverEconomyError> {
        let mut orders = Self::default();
        for (node, field, bits) in rows {
            if ![company_graph::ORDER_PERIOD, company_graph::LEAST_RATE].contains(&field.as_str()) {
                continue;
            }
            let value = company_graph::whole_number(f64::from_bits(*bits))
                .ok_or(ObserverEconomyError::InvalidProjection)?;
            let order = orders.0.entry(node.clone()).or_default();
            if field == company_graph::LEAST_RATE {
                order.least_rate_ppm = value;
            } else {
                order.period = value;
            }
        }
        Ok(orders)
    }

    /// The least rate that `company` ordered in `period`.
    fn least_rate_ppm(&self, scope: &str, company: CompanyId, period: u64) -> Option<u64> {
        let StableElementKey::Node { local_name, .. } = company_graph::company_key(scope, company)
        else {
            return None;
        };
        self.0
            .get(&local_name)
            .filter(|order| order.period == period)
            .map(|order| order.least_rate_ppm)
    }
}

/// What a company's decision is read with of the campaign's founding.
#[derive(Clone, Copy)]
pub(super) struct CompanyFounding<'a> {
    pub(super) capture: &'a CapturedEconomicCatalog,
    /// Whether the campaign's own rules decide on company portfolios.
    pub(super) holds_portfolios: bool,
    pub(super) scope: &'a str,
}

#[derive(Clone, Copy)]
pub(super) enum DecisionSubject {
    Company(CompanyId),
    Site(SiteId),
}
impl DecisionSubject {
    fn company_key(
        self,
        catalog: &CapturedEconomicCatalog,
    ) -> Result<Option<CompanyKey>, ObserverEconomyError> {
        let roster = catalog.national_companies();
        match self {
            Self::Company(company) => {
                let key = roster
                    .ok_or(ObserverEconomyError::CompanyPortfoliosNotCaptured)?
                    .companies
                    .iter()
                    .find(|row| row.key.id() == company)
                    .ok_or(ObserverEconomyError::CompanyDecisionAbsent)?
                    .key;
                Ok(Some(key))
            }
            Self::Site(site) => {
                if !catalog
                    .opening()
                    .sites
                    .iter()
                    .any(|row| row.site_id == site)
                {
                    return Err(ObserverEconomyError::SiteAbsent);
                }
                Ok(roster.and_then(|roster| {
                    roster
                        .members
                        .binary_search_by_key(&site, |row| row.site)
                        .ok()
                        .map(|index| roster.members[index].company)
                }))
            }
        }
    }
}

impl ObserverMaterialCursor {
    /// Inspect an owned site and its parent from the authenticated observer frame already on screen.
    /// # Errors
    /// Refuses unknown sites, a missing full-observer close, or a different campaign, period or source.
    pub fn site_company_decision_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CompanyDecisionReport>, ObserverEconomyError> {
        self.decision_for_frame(
            campaign,
            tick,
            DecisionSubject::Site(site),
            foundation,
            tick_hash,
        )
    }
    /// Borrow the exact governed outcome of this company's decision in the displayed frame.
    /// # Errors
    /// Refuses unavailable company policies or choices, and any mismatch in the supplied frame.
    pub fn company_decision_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        company: CompanyId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<CompanyDecisionReport, ObserverEconomyError> {
        self.decision_for_frame(
            campaign,
            tick,
            DecisionSubject::Company(company),
            foundation,
            tick_hash,
        )?
        .ok_or(ObserverEconomyError::CompanyDecisionAbsent)
    }

    fn decision_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        subject: DecisionSubject,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CompanyDecisionReport>, ObserverEconomyError> {
        let (expected, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        decision(
            campaign,
            CompanyFounding {
                capture: expected.economic_catalog(),
                holds_portfolios: expected.material_catalog().company_portfolios.is_some(),
                scope: expected.foundation_graph().scenario_scope(),
            },
            close.frame(&expected),
            subject,
        )
    }
}

/// The governed outcome of the subject's company at the close; `None` for a business of no company.
pub(super) fn decision(
    campaign: CampaignId,
    founding: CompanyFounding<'_>,
    close: ClosedFrame<'_>,
    subject: DecisionSubject,
) -> Result<Option<CompanyDecisionReport>, ObserverEconomyError> {
    let catalog = founding.capture;
    if !founding.holds_portfolios && catalog.national_companies().is_some() {
        // Each business judges for itself what to do with its money (ADR463): its company ranks nothing.
        return Err(ObserverEconomyError::CompanyPortfoliosNotCaptured);
    }
    if founding.holds_portfolios && catalog.national_companies().is_none() {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    let Some(key) = subject.company_key(catalog)? else {
        return Ok(None);
    };
    let rows = &close
        .register
        .company_portfolios()
        .ok_or(ObserverEconomyError::InvalidProjection)?
        .companies;
    let company = key.id();
    let evidence = rows
        .binary_search_by_key(&company, |row| row.company)
        .ok()
        .map(|index| &rows[index])
        .filter(|row| row.period == close.register.completed_tick())
        .ok_or(ObserverEconomyError::InvalidProjection)?;
    let least_rate_ppm = close
        .orders
        .least_rate_ppm(founding.scope, company, evidence.period)
        .ok_or(ObserverEconomyError::InvalidProjection)?;
    Ok(Some(CompanyDecisionReport {
        campaign,
        foundation_sha256: close.identity.foundation_digest(),
        tick_content_hash: *close.identity.tick_content_hash().as_bytes(),
        company_label: key.label(),
        evidence: evidence.clone(),
        least_rate_ppm,
    }))
}

impl ObserverEconomyReader {
    /// Read the company's ranking, its evidence and the order its script gave.
    /// # Errors
    /// Refuses restricted credentials, missing captures, unknown companies and a missing order.
    pub fn company_decision_receipt(
        &self,
        campaign: CampaignId,
        tick: u64,
        company: CompanyId,
    ) -> Result<CompanyDecisionReport, ObserverEconomyError> {
        self.decision_for(campaign, tick, DecisionSubject::Company(company), None)?
            .ok_or(ObserverEconomyError::CompanyDecisionAbsent)
    }

    /// Inspect the investment order of the captured parent of a selected site at this close.
    /// A known site without captured membership has no company decision.
    /// # Errors
    /// Refuses restricted credentials, unknown sites, missing periods, a changed frame or inconsistent evidence.
    pub fn site_company_decision_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        site: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<Option<CompanyDecisionReport>, ObserverEconomyError> {
        self.decision_for(
            campaign,
            tick,
            DecisionSubject::Site(site),
            Some((foundation, tick_hash)),
        )
    }
    fn decision_for(
        &self,
        campaign: CampaignId,
        tick: u64,
        subject: DecisionSubject,
        frame: Option<([u8; 32], [u8; 32])>,
    ) -> Result<Option<CompanyDecisionReport>, ObserverEconomyError> {
        self.with_statement_source(campaign, tick, |tx, expected| {
            if tick == 0 {
                return Err(ObserverEconomyError::TickAbsent);
            }
            let mut cursor = None;
            let source = crate::observer_material::committed_receipts(
                tx,
                campaign,
                tick,
                expected,
                &mut cursor,
                None,
            )?;
            let hash = *source.identity.tick_content_hash().as_bytes();
            let (foundation, tick_hash) = frame.unwrap_or((expected.digest(), hash));
            let result = cursor
                .as_ref()
                .ok_or(ObserverEconomyError::InvalidProjection)?
                .decision_for_frame(campaign, tick, subject, foundation, tick_hash)?;
            Ok((result, Some(hash)))
        })
    }
}

impl Serialize for CompanyDecisionReport {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let evidence = &self.evidence;
        let processes: Vec<_> = evidence
            .ranked()
            .into_iter()
            .map(|process| {
                json!({
                    "site": michigan_economy::digest_hex(&process.site.as_bytes()),
                    "process": michigan_economy::digest_hex(&process.process.as_bytes()),
                    "produced_batches": process.produced_batches,
                    "capacity_batches": process.capacity_batches,
                    "unmet_accepted_units": process.unmet_accepted_units,
                    "used_service_batches": process.used_service_batches,
                    "replacement_units": process.replacement,
                    "expansion_units": process.expansion,
                    "unit_price_micros": process.unit_price.micro_units().to_string(),
                    "free_cash_micros": process.free_cash.micro_units().to_string(),
                    "earnings_budget_micros": process.earnings_budget.micro_units().to_string(),
                    "income_micros": process.income.micro_units().to_string(),
                    "capital_micros": process.capital.micro_units().to_string(),
                    "rate_of_profit_ppm": process.rate_ppm().map(|rate| rate.to_string()),
                })
            })
            .collect();
        let plan: Vec<_> = evidence
            .plan(self.least_rate_ppm)
            .map_err(|_| S::Error::custom("the company order does not add up"))?
            .iter()
            .map(|limit| {
                json!({
                    "site": michigan_economy::digest_hex(&limit.site.as_bytes()),
                    "process": michigan_economy::digest_hex(&limit.process.as_bytes()),
                    "replacement_units": limit.replacement,
                    "expansion_units": limit.expansion,
                    "treasury_funding_micros": limit.funding.micro_units().to_string(),
                })
            })
            .collect();
        json!({
            "version": 2,
            "campaign": self.campaign.as_uuid().to_string(),
            "resolve_tick": evidence.period,
            "foundation_sha256": michigan_economy::digest_hex(&self.foundation_sha256),
            "tick_content_hash": michigan_economy::digest_hex(&self.tick_content_hash),
            "company": michigan_economy::digest_hex(&evidence.company.as_bytes()),
            "least_rate_ppm": self.least_rate_ppm.to_string(),
            "plan": plan,
            "evidence": {
                "treasury_available_micros": evidence.treasury_available.micro_units().to_string(),
                "processes": processes,
            }
        })
        .serialize(serializer)
    }
}
