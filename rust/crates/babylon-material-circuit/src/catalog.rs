//! Immutable authored definitions shared by every period of one campaign.
//!
//! The catalog is canonicalized, validated and hashed once. Every period borrows
//! it; no definition is cloned into [`crate::MaterialCircuitState`].

use crate::CompanyPortfolioPolicy;
use std::collections::BTreeSet;

use babylon_kernel::content_digest;

use crate::CompanyPayoutPolicy;
use crate::GoodId;
use crate::LogisticsNodeId;
use crate::RouteId;
use crate::SiteId;
use crate::UnitId;
use crate::{
    AidMandate, CapacitySupply, CommodityDefinition, CommodityKind, HouseholdNeed,
    HouseholdPurchaseShare, HouseholdTimePolicy, InputOutputCoefficient, LaborCoefficient,
    MaintenanceBinding, MaterialCircuitError, MerchantHandling, MerchantHandlingCoefficient,
    ProcessOutput, ProductiveEquipment, RollingProcessSupply, RouteStage, ServiceInputPolicy,
    SiteLogisticsNode, SupplierRoute, SupplierTransport, TradeTerms, MAX_HOUSEHOLD_NEEDS,
    MAX_HOUSEHOLD_WANTS, MAX_INPUT_COEFFICIENTS, MAX_MATERIAL_CIRCUIT_ROWS, MAX_SUPPLIER_ROUTES,
};
use std::collections::{BTreeMap, HashMap};

/// Mutable authored input for admission as a campaign catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialCatalogDefinition {
    pub company_portfolios: Option<CompanyPortfolioPolicy>,
    pub company_payouts: Vec<CompanyPayoutPolicy>,
    pub capacity_policy: CapacitySupply,
    pub site_logistics_nodes: Vec<SiteLogisticsNode>,
    pub process_outputs: Vec<ProcessOutput>,
    pub input_coefficients: Vec<InputOutputCoefficient>,
    pub labor_coefficients: Vec<LaborCoefficient>,
    /// Each trade's terms and workplaces. A workplace that none names stores all its hours, stands in no account of
    /// labour and pays everybody the same.
    pub trades: Vec<TradeTerms>,
    pub commodities: Vec<CommodityDefinition>,
    pub supplier_routes: Vec<SupplierRoute>,
    pub route_stages: Vec<RouteStage>,
    pub merchants: Vec<MerchantHandling>,
    pub handling_coefficients: Vec<MerchantHandlingCoefficient>,
    pub maintenance_binding: Option<MaintenanceBinding>,
    pub aid_mandates: Vec<AidMandate>,
    pub household_time_policy: Vec<HouseholdTimePolicy>,
    pub service_inputs: Vec<ServiceInputPolicy>,
    pub household_needs: Vec<HouseholdNeed>,
    /// The products that clear by price, or `None` for the posted-price rules.
    pub market_clearing: Option<crate::MarketClearingPolicy>,
}

/// Validated campaign definitions and their immutable identity.
///
/// An admitted catalog cannot be mutated while retaining its old identity:
///
/// ```compile_fail
/// use babylon_material_circuit::MaterialCatalog;
/// fn stale_identity(catalog: &mut MaterialCatalog) {
///     catalog.process_outputs[0].quantity_per_batch += 1;
/// }
/// ```
///
/// Changes require consuming it with [`MaterialCatalog::into_definition`] and
/// admitting the resulting definitions again with [`MaterialCatalog::try_new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialCatalog {
    definition: MaterialCatalogDefinition,
    catalog_digest: [u8; 32],
    /// Where each route's stages start and end in the definition's sorted rows. A period asks for the
    /// stages of a route several million times.
    stages: HashMap<RouteId, (usize, usize)>,
}

impl std::ops::Deref for MaterialCatalog {
    type Target = MaterialCatalogDefinition;
    fn deref(&self) -> &Self::Target {
        &self.definition
    }
}

impl MaterialCatalog {
    /// Canonicalize, validate and hash one authored definition set.
    ///
    /// # Errors
    /// Returns the first row-bound, duplicate, route, coefficient, or definition
    /// refusal without publishing a digest.
    pub fn try_new(
        mut definition: MaterialCatalogDefinition,
    ) -> Result<Self, MaterialCircuitError> {
        definition.canonicalize();
        definition.validate()?;
        let catalog_digest = digest(&definition)?;
        let mut stages = HashMap::<_, (usize, usize)>::new();
        for (at, row) in definition.route_stages.iter().enumerate() {
            stages.entry(row.route_id).or_insert((at, at)).1 = at + 1;
        }
        Ok(Self {
            definition,
            catalog_digest,
            stages,
        })
    }

    /// The stages of `route` in their order; none for a route without any.
    pub(crate) fn stages_of(&self, route: RouteId) -> &[RouteStage] {
        self.stages
            .get(&route)
            .map_or(&[], |&(start, end)| &self.route_stages[start..end])
    }

    /// Return the construction input, consuming the admitted catalog.
    #[must_use]
    pub fn into_definition(self) -> MaterialCatalogDefinition {
        self.definition
    }

    /// Whether the catalog's people look for work in their place: its market policy asks for
    /// `SeekingInPlace`, so a period is staffed with `staff_in_places` and no other way (PER-371).
    #[must_use]
    pub fn seeks_in_place(&self) -> bool {
        self.market_clearing.as_ref().is_some_and(|policy| {
            crate::adjustment::asks(&policy.adjustments, crate::AdjustmentRule::SeekingInPlace)
        })
    }

    /// Digest of the canonical admitted definitions.
    #[must_use]
    pub const fn catalog_digest(&self) -> [u8; 32] {
        self.catalog_digest
    }
}

impl MaterialCatalogDefinition {
    /// Authored equipment definitions, when the rolling policy is equipment-owned.
    #[must_use]
    pub fn equipment_content(&self) -> Option<&ProductiveEquipment> {
        match &self.capacity_policy {
            CapacitySupply::Rolling(rows) => match &rows.processes {
                RollingProcessSupply::Equipment(content) => Some(content),
                RollingProcessSupply::CapturedNameplate(_) => None,
            },
            CapacitySupply::FiniteSchedule => None,
        }
    }

    /// The part of a workplace's hours that goes into what it makes, in ten-thousandths (ADR322 H2).
    #[must_use]
    pub fn storing_bps(&self, site: SiteId) -> u16 {
        self.trade_of(site)
            .and_then(|trade| trade.making_bps)
            .unwrap_or(TradeTerms::WHOLE_BPS)
    }

    /// The terms of a workplace's trade, where one names it.
    #[must_use]
    pub fn trade_of(&self, site: SiteId) -> Option<&TradeTerms> {
        self.trades
            .iter()
            .find(|trade| trade.sites.binary_search(&site).is_ok())
    }

    /// Exact grams per native unit for one declared commodity.
    ///
    /// # Errors
    /// Refuses an undeclared commodity or unit.
    pub fn grams_per_unit(&self, good: GoodId, unit: UnitId) -> Result<u64, MaterialCircuitError> {
        let index = self
            .commodities
            .binary_search_by_key(&(good, unit), |row| (row.good_id, row.unit_id))
            .map_err(|_| MaterialCircuitError::MassInvariant)?;
        self.commodities[index].grams_per_unit()
    }

    pub(crate) fn validate(&self) -> Result<(), MaterialCircuitError> {
        let limits = [
            (self.site_logistics_nodes.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.process_outputs.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.input_coefficients.len(), MAX_INPUT_COEFFICIENTS),
            (self.labor_coefficients.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (
                self.trades
                    .iter()
                    .map(|trade| trade.sites.len() + trade.pay.len())
                    .sum(),
                MAX_MATERIAL_CIRCUIT_ROWS,
            ),
            (self.commodities.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.supplier_routes.len(), MAX_SUPPLIER_ROUTES),
            (self.route_stages.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.merchants.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.handling_coefficients.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.aid_mandates.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.household_time_policy.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.service_inputs.len(), MAX_MATERIAL_CIRCUIT_ROWS),
            (self.household_needs.len(), MAX_HOUSEHOLD_NEEDS),
        ];
        if limits.iter().any(|(length, limit)| length > limit) {
            return Err(MaterialCircuitError::RowLimit);
        }
        if let CapacitySupply::Rolling(rows) = &self.capacity_policy {
            let process_rows = match &rows.processes {
                RollingProcessSupply::CapturedNameplate(rows) => rows.len(),
                RollingProcessSupply::Equipment(content) => content.bindings.len(),
            };
            if process_rows > MAX_MATERIAL_CIRCUIT_ROWS
                || rows.shared.len() > MAX_MATERIAL_CIRCUIT_ROWS
            {
                return Err(MaterialCircuitError::RowLimit);
            }
        }
        crate::financial::validate_company_policy(&self.company_payouts)?;
        if self.company_portfolios.is_some() && self.company_payouts.is_empty() {
            return Err(MaterialCircuitError::FinancialInvariant);
        }
        self.validate_unique()?;
        self.validate_routes()?;
        self.validate_processes()?;
        self.validate_definitions()?;
        self.validate_market_clearing()
    }

    fn names_a_site_in_two_trades(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        self.trades
            .iter()
            .flat_map(|trade| &trade.sites)
            .any(|site| !seen.insert(*site))
    }

    fn validate_unique(&self) -> Result<(), MaterialCircuitError> {
        let duplicate =
            crate::transition::has_duplicate(&self.site_logistics_nodes, |row| row.site_id)
                || crate::transition::has_duplicate(&self.process_outputs, |row| row.process_id)
                || crate::transition::has_duplicate(&self.input_coefficients, |row| {
                    (row.process_id, row.good_id, row.unit_id)
                })
                || crate::transition::has_duplicate(&self.labor_coefficients, |row| row.process_id)
                || self.names_a_site_in_two_trades()
                || crate::transition::has_duplicate(&self.commodities, |row| {
                    (row.good_id, row.unit_id)
                })
                || crate::transition::has_duplicate(&self.supplier_routes, |row| {
                    (
                        row.buyer_site_id,
                        row.supplier_site_id,
                        row.good_id,
                        row.unit_id,
                    )
                })
                || crate::transition::has_duplicate(&self.route_stages, |row| {
                    (row.route_id, row.stage_index)
                })
                || crate::transition::has_duplicate(&self.merchants, |row| row.site_id)
                || crate::transition::has_duplicate(&self.handling_coefficients, |row| {
                    (row.site_id, row.good_id, row.unit_id)
                })
                || crate::transition::has_duplicate(&self.aid_mandates, |row| row.id)
                || crate::transition::has_duplicate(&self.household_time_policy, |row| {
                    row.principal_id
                })
                || crate::transition::has_duplicate(&self.service_inputs, |row| {
                    (
                        row.buyer_site_id,
                        row.good_id,
                        row.unit_id,
                        row.provider_site_id,
                    )
                })
                || crate::transition::has_duplicate(&self.household_needs, |row| {
                    (row.principal_id, row.good_id, row.unit_id)
                });
        if duplicate {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        Ok(())
    }

    fn validate_routes(&self) -> Result<(), MaterialCircuitError> {
        let route_ids: BTreeSet<_> = self.route_stages.iter().map(|row| row.route_id).collect();
        for route in route_ids {
            crate::transition::validate_route_stages(self.route_stages(route))?;
        }
        let mut modes = BTreeMap::new();
        for supplier in &self.supplier_routes {
            if modes
                .insert(supplier.route_id, supplier.transport_kind)
                .is_some_and(|previous| previous != supplier.transport_kind)
            {
                return Err(MaterialCircuitError::RouteInvariant);
            }
            let stages = self.route_stages(supplier.route_id);
            match supplier.transport_kind {
                SupplierTransport::Local => {
                    if !stages.is_empty()
                        || supplier.supplier_site_id == supplier.buyer_site_id
                        || self.site_node(supplier.supplier_site_id).is_none()
                        || self.site_node(supplier.buyer_site_id).is_none()
                    {
                        return Err(MaterialCircuitError::RouteInvariant);
                    }
                }
                SupplierTransport::Staged => {
                    if stages.is_empty()
                        || self.site_node(supplier.supplier_site_id) != Some(stages[0].from_node_id)
                        || self.site_node(supplier.buyer_site_id)
                            != Some(stages[stages.len() - 1].to_node_id)
                    {
                        return Err(MaterialCircuitError::RouteInvariant);
                    }
                }
            }
            self.grams_per_unit(supplier.good_id, supplier.unit_id)?;
        }
        if self
            .commodities
            .iter()
            .any(|row| matches!(row.kind, CommodityKind::Storable { grams_per_unit: 0 }))
        {
            return Err(MaterialCircuitError::MassInvariant);
        }
        for row in &self.merchants {
            if self.site_node(row.site_id).is_none() {
                return Err(MaterialCircuitError::MerchantInvariant);
            }
        }
        Ok(())
    }

    fn validate_processes(&self) -> Result<(), MaterialCircuitError> {
        let process_ids: BTreeSet<_> = self
            .process_outputs
            .iter()
            .map(|row| row.process_id)
            .collect();
        if self
            .process_outputs
            .iter()
            .any(|row| row.quantity_per_batch == 0)
        {
            return Err(MaterialCircuitError::ZeroQuantity);
        }
        if self
            .input_coefficients
            .iter()
            .any(|row| row.quantity_per_batch == 0 || !process_ids.contains(&row.process_id))
        {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        if self
            .labor_coefficients
            .iter()
            .any(|row| row.quantity_per_batch == 0 || !process_ids.contains(&row.process_id))
        {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        if self.process_outputs.len() != self.labor_coefficients.len() {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        if self.trades.iter().any(|trade| {
            !trade.is_well_formed()
                || trade.sites.is_empty()
                || trade
                    .sites
                    .iter()
                    .any(|site| self.site_node(*site).is_none())
        }) {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        for row in &self.handling_coefficients {
            if row.hours_per_unit == 0
                || row.units == 0
                || !self
                    .merchants
                    .iter()
                    .any(|merchant| merchant.site_id == row.site_id)
            {
                return Err(MaterialCircuitError::MerchantInvariant);
            }
            self.grams_per_unit(row.good_id, row.unit_id)?;
        }
        Ok(())
    }

    fn validate_definitions(&self) -> Result<(), MaterialCircuitError> {
        for mandate in &self.aid_mandates {
            mandate.validate()?;
        }
        let mut burden_count = 0_usize;
        for policy in &self.household_time_policy {
            policy
                .eligible_persons
                .checked_mul(policy.hours_per_eligible_person)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            burden_count = burden_count
                .checked_add(policy.unmet_burdens.len())
                .ok_or(MaterialCircuitError::Arithmetic)?;
            if burden_count > MAX_MATERIAL_CIRCUIT_ROWS {
                return Err(MaterialCircuitError::RowLimit);
            }
            if policy.hours_per_eligible_person == 0 {
                return Err(MaterialCircuitError::HouseholdTimeInvariant);
            }
            let mut burdens = BTreeSet::new();
            for burden in &policy.unmet_burdens {
                if burden.hours_per_unmet_unit == 0
                    || !burdens.insert((burden.good_id, burden.unit_id))
                {
                    return Err(MaterialCircuitError::HouseholdTimeInvariant);
                }
            }
        }
        for policy in &self.service_inputs {
            if policy.quantity_per_period == 0 || policy.cash_floor.micro_units() < 0 {
                return Err(MaterialCircuitError::ServiceInvariant);
            }
        }
        for need in &self.household_needs {
            if need.units_per_basis == 0 {
                return Err(MaterialCircuitError::ZeroQuantity);
            }
        }
        if let Some(binding) = &self.maintenance_binding {
            if binding.spare_units_per_job == 0
                || binding.labor_units_per_job == 0
                || binding.enabled_batches_per_job == 0
                || binding.maximum_jobs_per_period == 0
                || binding.spare_unit_id == binding.labor_unit_id
            {
                return Err(MaterialCircuitError::MaintenanceInvariant);
            }
            binding
                .maximum_jobs_per_period
                .checked_mul(binding.enabled_batches_per_job)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        if let Some(content) = self.equipment_content() {
            crate::equipment::validate_content(content)?;
        }
        Ok(())
    }

    /// The order of paying names each product once, only declared ones, and every storable good
    /// a household buys.
    fn validate_market_clearing(&self) -> Result<(), MaterialCircuitError> {
        let Some(policy) = &self.market_clearing else {
            return Ok(());
        };
        crate::adjustment::admit(&policy.adjustments)?;
        // PF4 reads the people looking for work in a workplace's place: it needs them.
        if policy.employers_move_pay
            && !crate::adjustment::asks(&policy.adjustments, crate::AdjustmentRule::SeekingInPlace)
        {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        // Grants that cover a shortfall (ADR381) size the offers of budgets that follow receipts or spend idle cash.
        if policy.public_grants_cover_shortfalls
            && !(policy.public_budgets_follow_receipts || policy.public_budgets_spend_idle_cash)
        {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        // Growth out of surplus (ADR463) is saved for before the owners are paid. It decides who buys machines, so no
        // company ranks its workplaces for them beside it (ADR421): a catalog holds one such rule.
        if policy.growth_out_of_surplus.is_some_and(|terms| {
            !policy.equipment_fund_before_payout
                || !terms.valid()
                || self.company_portfolios.is_some()
        }) {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        // Public debt (ADR362) is paid from budgets that follow receipts or spend idle cash.
        if let Some(terms) = &policy.public_debt {
            let funded =
                policy.public_budgets_follow_receipts || policy.public_budgets_spend_idle_cash;
            let ordered = |ids: &mut dyn Iterator<Item = [u8; 32]>| {
                let ids: Vec<_> = ids.collect();
                ids.len() <= crate::MAX_MATERIAL_CIRCUIT_ROWS && ids.windows(2).all(|w| w[0] < w[1])
            };
            if !funded
                || terms.base_rate_bps > terms.highest_rate_bps
                || terms.highest_rate_bps > 10_000
                || terms.bound_periods == 0
                || terms.opening_debt.micro_units() < 0
                || !ordered(&mut terms.borrowers.iter().map(|b| b.account.as_bytes()))
                || terms
                    .borrowers
                    .iter()
                    .any(|b| !ordered(&mut b.lenders.iter().map(|l| l.as_bytes())))
            {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
        }
        if let Some(terms) = &policy.share_market {
            crate::share_market::validate_terms(terms)?;
        }
        let declared: BTreeMap<(GoodId, UnitId), bool> = self
            .commodities
            .iter()
            .map(|row| {
                (
                    (row.good_id, row.unit_id),
                    matches!(row.kind, CommodityKind::Storable { .. }),
                )
            })
            .collect();
        let named: BTreeSet<_> = policy.paying_order.iter().copied().collect();
        let mut want_keys = BTreeSet::new();
        if policy.household_wants.len() > MAX_HOUSEHOLD_WANTS
            || policy.household_wants.iter().any(|want| {
                want.units_per_basis == 0
                    || want.scale_bps == 0
                    || want.scale_bps > crate::MAX_WANT_SCALE_BPS
                    || !named.contains(&(want.good_id, want.unit_id))
                    || !want_keys.insert((want.principal_id, want.tier, want.good_id, want.unit_id))
            })
        {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        if policy.paying_order.is_empty()
            || named.len() != policy.paying_order.len()
            || policy
                .paying_order
                .iter()
                .any(|key| !declared.contains_key(key))
            || self.household_needs.iter().any(|need| {
                let key = (need.good_id, need.unit_id);
                declared.get(&key) == Some(&true) && !named.contains(&key)
            })
        {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        crate::technique::validate_ranges(policy, self.equipment_content())?;
        let services = declared.iter().filter(|(_, storable)| !**storable);
        let shareable = named.into_iter().chain(services.map(|(&key, _)| key));
        validate_shares(policy, &shareable.collect())
    }

    pub(crate) fn route_stages(&self, route: RouteId) -> &[RouteStage] {
        let start = self
            .route_stages
            .partition_point(|row| row.route_id < route);
        let end = self
            .route_stages
            .partition_point(|row| row.route_id <= route);
        &self.route_stages[start..end]
    }

    fn site_node(&self, site: SiteId) -> Option<LogisticsNodeId> {
        self.site_logistics_nodes
            .binary_search_by_key(&site, |row| row.site_id)
            .ok()
            .map(|index| self.site_logistics_nodes[index].node_id)
    }
}

/// The two tables of shared custom (C1, C4) stand on their own: bounded, canonical, every weight and every
/// reach under a share positive, every seller of a share with a reach row, every product one that clears by
/// price (so that a product's markets are contiguous in the paying order) or a service left out of that order,
/// which is public provision and is dealt by its weights alone, and no reach without a share (it
/// would lie outside the digest, which writes the tables only when there are shares).
fn validate_shares(
    policy: &crate::MarketClearingPolicy,
    shareable: &BTreeSet<(GoodId, UnitId)>,
) -> Result<(), MaterialCircuitError> {
    let (shares, reaches) = (&policy.household_shares, &policy.seller_reaches);
    if shares.len() > MAX_HOUSEHOLD_NEEDS || reaches.len() > MAX_HOUSEHOLD_NEEDS {
        return Err(MaterialCircuitError::RowLimit);
    }
    let unsorted = shares.windows(2).any(|pair| pair[0].key() >= pair[1].key())
        || reaches.windows(2).any(|pair| {
            (pair[0].site_id, pair[0].good_id, pair[0].unit_id)
                >= (pair[1].site_id, pair[1].good_id, pair[1].unit_id)
        });
    if unsorted || (shares.is_empty() && !reaches.is_empty()) {
        return Err(MaterialCircuitError::FinalDemandInvariant);
    }
    for share in shares {
        let reach = policy.reach_of(share.seller_site_id, share.good_id, share.unit_id);
        if share.weight == 0
            || reach.is_none_or(|units| units == 0)
            || !shareable.contains(&(share.good_id, share.unit_id))
        {
            return Err(MaterialCircuitError::FinalDemandInvariant);
        }
    }
    Ok(())
}

/// Hash one canonical catalog.
///
/// # Errors
/// Returns the first encoding refusal without publishing a digest.
pub(crate) fn digest(
    catalog: &MaterialCatalogDefinition,
) -> Result<[u8; 32], MaterialCircuitError> {
    Ok(content_digest::sha256_of(&crate::wire::catalog_bytes(
        catalog,
    )?))
}

impl MaterialCatalogDefinition {
    fn canonicalize(&mut self) {
        self.company_payouts.sort_by_key(|r| r.company);
        for row in &mut self.company_payouts {
            row.claims.sort_unstable_by_key(|c| c.0);
        }
        self.site_logistics_nodes.sort();
        self.process_outputs.sort();
        self.input_coefficients.sort();
        self.labor_coefficients.sort();
        for trade in &mut self.trades {
            trade.sites.sort_unstable();
            trade.pay.sort_unstable();
        }
        self.trades.sort();
        self.commodities
            .sort_by_key(|row| (row.good_id, row.unit_id));
        self.supplier_routes.sort();
        self.route_stages.sort();
        self.merchants.sort();
        self.handling_coefficients.sort();
        self.aid_mandates.sort_by_key(|row| row.id);
        self.household_time_policy
            .sort_by_key(|row| row.principal_id);
        for policy in &mut self.household_time_policy {
            policy
                .unmet_burdens
                .sort_by_key(|row| (row.good_id, row.unit_id));
        }
        self.service_inputs.sort_by_key(|row| {
            (
                row.buyer_site_id,
                row.good_id,
                row.unit_id,
                row.provider_site_id,
            )
        });
        self.household_needs
            .sort_by_key(|row| (row.principal_id, row.good_id, row.unit_id));
        if let Some(policy) = &mut self.market_clearing {
            policy
                .household_wants
                .sort_by_key(|row| (row.principal_id, row.tier, row.good_id, row.unit_id));
            policy
                .household_shares
                .sort_by_key(HouseholdPurchaseShare::key);
            policy
                .seller_reaches
                .sort_by_key(|row| (row.site_id, row.good_id, row.unit_id));
            policy.mechanization.sort_by_key(|row| row.process_id);
            policy
                .mechanization_industries
                .sort_by_key(|row| row.definition_id);
        }
        crate::capacity::canonicalize_policy(&mut self.capacity_policy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        adjustment, AccountId, AdjustmentRule, EquipmentDefinitionId, FinalDemandPrincipalId,
        HouseholdNeedBasis, HouseholdWant, MarketClearingPolicy, MechanizationIndustry,
        MechanizationRange, ProcessId, SellerOpeningReach, WantTier,
    };
    use babylon_kernel::currency::Currency;

    const PINNED_BASE_DIGEST: [u8; 32] = [
        45, 217, 79, 34, 238, 57, 4, 28, 215, 33, 7, 185, 21, 72, 34, 167, 59, 200, 187, 74, 130,
        172, 93, 155, 160, 7, 158, 178, 154, 209, 170, 125,
    ];

    /// The digest of the catalog of `buying(&[8])`: one row of one buyer and service.
    const PINNED_ONE_SERVICE_ROW_DIGEST: [u8; 32] = [
        3, 158, 156, 57, 81, 248, 134, 151, 240, 154, 104, 124, 31, 122, 112, 123, 42, 222, 158,
        150, 162, 103, 233, 170, 194, 217, 132, 109, 88, 97, 105, 37,
    ];

    /// The digest of a market policy with no wants, as it was before wants existed.
    const PINNED_POLICY_DIGEST: [u8; 32] = [
        79, 35, 61, 235, 96, 80, 116, 63, 67, 215, 134, 178, 2, 40, 152, 5, 119, 138, 172, 34, 5,
        117, 185, 146, 251, 13, 226, 77, 88, 99, 168, 184,
    ];

    fn good(n: u8) -> GoodId {
        GoodId::from_bytes([n; 32])
    }

    fn unit(n: u8) -> UnitId {
        UnitId::from_bytes([n; 32])
    }

    fn storable(n: u8) -> CommodityDefinition {
        CommodityDefinition {
            good_id: good(n),
            unit_id: unit(n),
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        }
    }

    /// Two storable goods; a household needs the first.
    fn base() -> MaterialCatalogDefinition {
        MaterialCatalogDefinition {
            company_portfolios: None,
            company_payouts: vec![],
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![],
            process_outputs: vec![],
            input_coefficients: vec![],
            trades: vec![],
            labor_coefficients: vec![],
            commodities: vec![storable(1), storable(2)],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![HouseholdNeed {
                principal_id: FinalDemandPrincipalId::from_bytes([9; 32]),
                good_id: good(1),
                unit_id: unit(1),
                basis: HouseholdNeedBasis::Persons,
                units_per_basis: 1,
            }],
            market_clearing: None,
        }
    }

    fn policy(order: &[u8]) -> MarketClearingPolicy {
        MarketClearingPolicy {
            paying_order: order.iter().map(|&n| (good(n), unit(n))).collect(),
            household_wants: vec![],
            plans_from_spare_money: false,
            service_inputs_from_the_market: false,
            equipment_from_free_cash: false,
            equipment_from_any_maker: false,
            inputs_follow_labour: false,
            equipment_paid_at_delivery: false,
            equipment_without_opening_ceiling: false,
            equipment_from_realized_surplus: false,
            public_budgets_follow_receipts: false,
            equipment_advance_at_order: false,
            households_budget_each_need: false,
            equipment_fund_before_payout: false,
            restock_moves_to_other_makers: false,
            restock_soonest_maker_first: false,
            public_budgets_spend_idle_cash: false,
            restart_reads_every_supplier: false,
            restart_counts_orders_and_idle_machines: false,
            restart_prices_unoffered_input_free: false,
            owners_put_in_wages: false,
            equipment_on_order_at_opening: false,
            merchants_plan_room: false,
            merchants_plan_held_back: false,
            equipment_ordered_ahead: false,
            mechanize_on_reinvest: false,
            mechanization: Vec::new(),
            mechanization_industries: Vec::new(),
            services_follow_hours_worked: false,
            hiring_reads_refused_services: false,
            services_serve_workplaces_first: false,
            bills_between_businesses: false,
            limits_share_the_margin: false,
            restock_by_shares: false,
            employers_move_pay: false,
            makers_close_the_gap_in_parts: false,
            owners_restart_in_part: false,
            public_grants_cover_shortfalls: false,
            payouts_without_period_cap: false,
            equipment_fund_counts_savings: false,
            households_budget_each_want: false,
            households_limit_each_unit: false,
            hands_go_where_they_pay: false,
            equipment_soonest_maker_first: false,
            growth_out_of_surplus: None,
            public_debt: None,
            share_market: None,
            household_shares: Vec::new(),
            seller_reaches: Vec::new(),
            adjustments: Vec::new(),
        }
    }

    fn refused(definition: MaterialCatalogDefinition) -> bool {
        matches!(
            MaterialCatalog::try_new(definition),
            Err(MaterialCircuitError::MarketClearingInvariant)
        )
    }

    fn shop(units: u64) -> MaterialCatalogDefinition {
        let mut definition = base();
        let site = crate::SiteId::from_bytes([5; 32]);
        definition.site_logistics_nodes = vec![crate::SiteLogisticsNode {
            site_id: site,
            node_id: crate::LogisticsNodeId::from_bytes([5; 32]),
        }];
        definition.merchants = vec![crate::MerchantHandling {
            site_id: site,
            location: "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
            role: crate::MerchantRole::Retail,
            capacity_id: crate::CorridorId::from_bytes([6; 32]),
            labor_unit_id: unit(7),
        }];
        definition.handling_coefficients = vec![MerchantHandlingCoefficient {
            site_id: site,
            good_id: good(1),
            unit_id: unit(1),
            hours_per_unit: 3,
            units,
        }];
        definition
    }

    #[test]
    fn a_block_of_units_takes_its_hours_rounded_up() {
        use crate::transition::merchant_admission;
        let catalog = MaterialCatalog::try_new(shop(40)).expect("the shop catalog is valid");
        let site = crate::SiteId::from_bytes([5; 32]);
        let hours = |quantity| {
            merchant_admission::handling_hours(&catalog, site, good(1), unit(1), quantity)
        };
        assert_eq!(
            [hours(1), hours(40), hours(41), hours(0)],
            [Ok(1), Ok(3), Ok(4), Ok(0)]
        );
        let units =
            |hours| merchant_admission::handled_units(&catalog, site, good(1), unit(1), hours);
        assert_eq!([units(1), units(3), units(4)], [Ok(13), Ok(40), Ok(53)]);
        assert_eq!(
            merchant_admission::handling_cost_per_unit(3, 40, 30_000_000),
            Ok(2_250_000)
        );
        assert_eq!(
            merchant_admission::handling_cost_per_unit(1, 3, 10_000_000),
            Ok(3_333_334)
        );
        assert_eq!(
            merchant_admission::handling_cost_per_unit(1, 3, -1),
            Err(MaterialCircuitError::Arithmetic)
        );
    }

    #[test]
    fn a_row_of_zero_units_is_refused() {
        assert!(matches!(
            MaterialCatalog::try_new(shop(0)),
            Err(MaterialCircuitError::MerchantInvariant)
        ));
    }

    #[test]
    fn blocks_change_the_catalog_bytes_only_when_used() {
        let blocks = crate::wire::catalog_bytes(&shop(40)).expect("bytes");
        let ones = crate::wire::catalog_bytes(&shop(1)).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(blocks[head..head + 2], 10_u16.to_be_bytes());
        // Right after the version comes every byte the same catalog writes without it, then the tail.
        let mut tail = 1_u32.to_be_bytes().to_vec();
        tail.extend_from_slice(&40_u64.to_be_bytes());
        assert!(blocks.ends_with(&tail));
        assert_eq!(blocks[head + 2..blocks.len() - tail.len()], ones[head..]);
        assert_ne!(ones[head..head + 2], 10_u16.to_be_bytes());
        assert!(!ones.ends_with(&tail));
    }

    fn buying(providers: &[u8]) -> MaterialCatalogDefinition {
        let mut definition = base();
        definition.service_inputs = providers
            .iter()
            .map(|&provider| crate::ServiceInputPolicy {
                buyer_site_id: crate::SiteId::from_bytes([5; 32]),
                provider_site_id: crate::SiteId::from_bytes([provider; 32]),
                good_id: good(1),
                unit_id: unit(1),
                quantity_per_period: 10,
                maximum_purchase: 10,
                cash_floor: Currency::from_micro_units(0),
            })
            .collect();
        definition
    }

    #[test]
    fn a_second_row_of_a_provider_is_admitted() {
        let two = MaterialCatalog::try_new(buying(&[9, 8])).expect("two providers are admitted");
        let order: Vec<u8> = two
            .service_inputs
            .iter()
            .map(|row| row.provider_site_id.as_bytes()[0])
            .collect();
        assert_eq!(order, vec![8, 9], "the rows sort by provider last");
        assert!(matches!(
            MaterialCatalog::try_new(buying(&[8, 8])),
            Err(MaterialCircuitError::DuplicateRow)
        ));
    }

    #[test]
    fn one_row_a_service_keeps_its_bytes() {
        let catalog = MaterialCatalog::try_new(buying(&[8])).expect("one row is admitted");
        assert_eq!(catalog.catalog_digest(), PINNED_ONE_SERVICE_ROW_DIGEST);
    }

    #[test]
    fn a_catalog_without_a_market_policy_keeps_its_digest() {
        let catalog = MaterialCatalog::try_new(base()).expect("the base catalog is valid");
        assert_eq!(catalog.catalog_digest(), PINNED_BASE_DIGEST);
    }

    #[test]
    fn a_market_policy_without_wants_keeps_its_digest() {
        let mut with = base();
        with.market_clearing = Some(policy(&[1, 2]));
        let catalog = MaterialCatalog::try_new(with).expect("valid");
        assert_eq!(catalog.catalog_digest(), PINNED_POLICY_DIGEST);
    }

    #[test]
    fn one_row_a_product_keeps_its_bytes() {
        let rows = vec![
            want(9, WantTier::Comfort, 2, 3),
            want(9, WantTier::Luxury, 2, 1),
        ];
        let catalog = MaterialCatalog::try_new(with_wants(rows)).expect("valid");
        // Taken from the code before the two tables existed.
        assert_eq!(
            catalog.catalog_digest(),
            [
                73, 233, 43, 139, 22, 111, 224, 93, 50, 172, 36, 202, 125, 14, 207, 53, 183, 109,
                161, 119, 252, 99, 45, 142, 45, 55, 118, 235, 53, 194, 118, 193
            ]
        );
    }

    fn seller(n: u8) -> crate::SiteId {
        crate::SiteId::from_bytes([n; 32])
    }

    fn share(principal: u8, seller_site: u8, weight: u64) -> HouseholdPurchaseShare {
        HouseholdPurchaseShare {
            principal_id: FinalDemandPrincipalId::from_bytes([principal; 32]),
            seller_site_id: seller(seller_site),
            good_id: good(2),
            unit_id: unit(2),
            weight,
        }
    }

    fn reach(seller_site: u8, opening_reach: u64) -> SellerOpeningReach {
        SellerOpeningReach {
            site_id: seller(seller_site),
            good_id: good(2),
            unit_id: unit(2),
            opening_reach,
        }
    }

    fn sharing(
        shares: Vec<HouseholdPurchaseShare>,
        reaches: Vec<SellerOpeningReach>,
    ) -> MaterialCatalogDefinition {
        let mut definition = with_wants(vec![]);
        let order = definition.market_clearing.as_mut().expect("a policy");
        order.household_shares = shares;
        order.seller_reaches = reaches;
        definition
    }

    #[test]
    fn shares_write_version_twelve() {
        let plain = crate::wire::catalog_bytes(&with_wants(vec![])).expect("bytes");
        let shared = sharing(
            vec![share(9, 8, 4), share(9, 7, 6)],
            vec![reach(8, 50), reach(7, 100)],
        );
        let catalog = MaterialCatalog::try_new(shared).expect("valid");
        let bytes = crate::wire::catalog_bytes(&catalog).expect("bytes");
        let domain = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES;
        assert_eq!(&bytes[..domain.len()], domain);
        assert_eq!(bytes[domain.len()], 0);
        let head = domain.len() + 1;
        assert_eq!(bytes[head..head + 2], [0x00, 0x0c]);
        // The body is the bytes without shares, then the tail: shares, then reaches, each in key order.
        let mut tail = 2_u32.to_be_bytes().to_vec();
        for (seller_site, weight) in [(7_u8, 6_u64), (8, 4)] {
            tail.extend_from_slice(&[9; 32]);
            tail.extend_from_slice(&[seller_site; 32]);
            tail.extend_from_slice(&[2; 32]);
            tail.extend_from_slice(&[2; 32]);
            tail.extend_from_slice(&weight.to_be_bytes());
        }
        tail.extend_from_slice(&2_u32.to_be_bytes());
        for (seller_site, units) in [(7_u8, 100_u64), (8, 50)] {
            tail.extend_from_slice(&[seller_site; 32]);
            tail.extend_from_slice(&[2; 32]);
            tail.extend_from_slice(&[2; 32]);
            tail.extend_from_slice(&units.to_be_bytes());
        }
        assert_eq!(tail.len(), 4 + 2 * 136 + 4 + 2 * 104);
        assert!(bytes.ends_with(&tail));
        assert_eq!(
            &bytes[head + 2..bytes.len() - tail.len()],
            &plain[head..],
            "the bytes without shares come between the version and the tail"
        );
        let order = catalog.market_clearing.as_ref().expect("a policy");
        let principal = FinalDemandPrincipalId::from_bytes([9; 32]);
        let found = order.shares_of(principal, good(2), unit(2));
        assert_eq!(
            found.iter().map(|row| row.weight).collect::<Vec<_>>(),
            vec![6, 4]
        );
        assert_eq!(order.shares_of(principal, good(1), unit(1)), []);
        assert_eq!(order.reach_of(seller(8), good(2), unit(2)), Some(50));
        assert_eq!(order.reach_of(seller(9), good(2), unit(2)), None);
    }

    #[test]
    fn shares_are_refused_when_they_do_not_stand() {
        let ok = || vec![share(9, 7, 6), share(9, 8, 4)];
        let reaches = || vec![reach(7, 100), reach(8, 50)];
        MaterialCatalog::try_new(sharing(ok(), reaches())).expect("the pair is admitted");
        let invalid = |definition| {
            matches!(
                MaterialCatalog::try_new(definition),
                Err(MaterialCircuitError::FinalDemandInvariant)
            )
        };
        assert!(invalid(sharing(ok(), vec![reach(7, 100)])), "no reach");
        assert!(
            invalid(sharing(vec![share(9, 7, 0), share(9, 8, 4)], reaches())),
            "zero weight"
        );
        assert!(
            invalid(sharing(ok(), vec![reach(7, 100), reach(8, 0)])),
            "zero reach under a share"
        );
        assert!(
            invalid(sharing(vec![], reaches())),
            "reaches without shares"
        );
        assert!(
            invalid(sharing(vec![share(9, 7, 6), share(9, 7, 6)], reaches())),
            "one seller twice"
        );
        let mut elsewhere = share(9, 7, 6);
        elsewhere.good_id = good(3);
        elsewhere.unit_id = unit(3);
        let mut definition = sharing(vec![elsewhere, share(9, 8, 4)], reaches());
        definition.commodities.push(storable(3));
        assert!(invalid(definition), "a product outside the paying order");
    }

    #[test]
    fn a_market_policy_changes_the_digest_and_the_version() {
        let plain = MaterialCatalog::try_new(base()).expect("valid");
        let mut with = base();
        with.market_clearing = Some(policy(&[1, 2]));
        let with = MaterialCatalog::try_new(with).expect("valid");
        assert_ne!(plain.catalog_digest(), with.catalog_digest());
        let bytes = crate::wire::catalog_bytes(&with).expect("bytes");
        let head = b"babylon.material-catalog.v2".len() + 1;
        assert_eq!(bytes[head..head + 2], 6_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 2_u16.to_be_bytes());
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        assert_eq!(plain_bytes[head..head + 2], 2_u16.to_be_bytes());
        // The body is the unchanged body, then the tail.
        let body = &plain_bytes[head + 2..];
        assert_eq!(&bytes[head + 4..head + 4 + body.len()], body);
        let mut tail = 2_u32.to_be_bytes().to_vec();
        for n in [1_u8, 2] {
            tail.extend_from_slice(&[n; 32]);
            tail.extend_from_slice(&[n; 32]);
        }
        assert_eq!(&bytes[head + 4 + body.len()..], tail.as_slice());
    }

    fn asking(rules: &[AdjustmentRule]) -> MaterialCatalogDefinition {
        let mut definition = base();
        let mut order = policy(&[1, 2]);
        order.adjustments = rules.to_vec();
        definition.market_clearing = Some(order);
        definition
    }

    #[test]
    fn a_restart_that_counts_orders_writes_version_fifty_four() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .restart_counts_orders_and_idle_machines = true;
        let counting = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&counting).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 54_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn a_hiring_bound_that_reads_refusals_writes_version_fifty_five() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .hiring_reads_refused_services = true;
        let reading = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&reading).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 55_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn employers_move_pay_needs_the_seekers_and_writes_version_forty_one() {
        use crate::AdjustmentRule::{HiringWithinMeans, SeekingInPlace};
        let moving = |rules: &[AdjustmentRule]| {
            let mut definition = asking(rules);
            definition
                .market_clearing
                .as_mut()
                .expect("a policy")
                .employers_move_pay = true;
            definition
        };
        assert_eq!(
            MaterialCatalog::try_new(moving(&[HiringWithinMeans])).map(|_| ()),
            Err(MaterialCircuitError::MarketClearingInvariant),
            "PF4 reads the people looking for work in a place: it needs them"
        );
        let quiet = MaterialCatalog::try_new(asking(&[SeekingInPlace])).expect("valid");
        let moved = MaterialCatalog::try_new(moving(&[SeekingInPlace])).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&moved).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 41_u16.to_be_bytes());
        assert_eq!(
            &bytes[head + 2..],
            &plain[head..],
            "the switch adds its version and changes no other byte"
        );
    }

    #[test]
    fn grants_that_cover_a_shortfall_need_a_following_budget_and_write_version_forty_five() {
        let covering = |idle: bool| {
            let mut definition = asking(&[]);
            let policy = definition.market_clearing.as_mut().expect("a policy");
            policy.public_budgets_spend_idle_cash = idle;
            policy.public_grants_cover_shortfalls = true;
            definition
        };
        assert_eq!(
            MaterialCatalog::try_new(covering(false)).map(|_| ()),
            Err(MaterialCircuitError::MarketClearingInvariant),
            "a grant is sized where the budget follows receipts or spends idle cash"
        );
        let mut idle = asking(&[]);
        idle.market_clearing
            .as_mut()
            .expect("a policy")
            .public_budgets_spend_idle_cash = true;
        let quiet = MaterialCatalog::try_new(idle).expect("valid");
        let sized = MaterialCatalog::try_new(covering(true)).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&sized).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 26_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 45_u16.to_be_bytes());
        assert_eq!(
            &bytes[head + 4..],
            &plain[head + 2..],
            "the switch adds its version and changes no other byte"
        );
    }

    #[test]
    fn a_fund_that_counts_savings_writes_version_forty_seven() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .equipment_fund_counts_savings = true;
        let saving = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&saving).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 47_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn a_budget_for_each_want_writes_version_forty_eight() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .households_budget_each_want = true;
        let budgeted = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&budgeted).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 48_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn a_limit_on_a_unit_writes_version_forty_nine() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .households_limit_each_unit = true;
        let limited = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&limited).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 49_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn hands_that_go_where_they_pay_write_version_fifty() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .hands_go_where_they_pay = true;
        let sorted = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&sorted).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 50_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn the_soonest_maker_first_in_restocking_writes_version_fifty_two() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .restock_soonest_maker_first = true;
        let soonest = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&soonest).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 52_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn the_soonest_maker_first_writes_version_fifty_one() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .equipment_soonest_maker_first = true;
        let sorted = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&sorted).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 51_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain[head..]);
    }

    #[test]
    fn payouts_without_a_period_cap_write_version_forty_six() {
        let quiet = MaterialCatalog::try_new(asking(&[])).expect("valid");
        let mut definition = asking(&[]);
        definition
            .market_clearing
            .as_mut()
            .expect("a policy")
            .payouts_without_period_cap = true;
        let uncapped = MaterialCatalog::try_new(definition).expect("valid");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&uncapped).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 46_u16.to_be_bytes());
        assert_eq!(
            &bytes[head + 2..],
            &plain[head..],
            "the switch adds its version and changes no other byte"
        );
    }

    #[test]
    fn adjustments_write_version_nine_before_the_bytes_without_them() {
        use crate::AdjustmentRule::HiringWithinMeans;
        let asking = asking(&[HiringWithinMeans]);
        let mut quiet = asking.clone();
        quiet
            .market_clearing
            .as_mut()
            .expect("a policy")
            .adjustments = vec![];
        let bytes = crate::wire::catalog_bytes(&asking).expect("bytes");
        let plain = crate::wire::catalog_bytes(&quiet).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 9_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 1_u16.to_be_bytes());
        assert_eq!(bytes[head + 4], 1_u8);
        assert_eq!(&bytes[head + 5..], &plain[head..]);
        // Without A6's flag the list sits where A6's version would; with it, the list is first of the two.
        let mut spare = asking;
        spare
            .market_clearing
            .as_mut()
            .expect("a policy")
            .plans_from_spare_money = true;
        let bytes = crate::wire::catalog_bytes(&spare).expect("bytes");
        assert_eq!(bytes[head..head + 2], 9_u16.to_be_bytes());
        assert_eq!(bytes[head + 5..head + 7], 8_u16.to_be_bytes());
    }

    #[test]
    fn a_restart_writes_its_periods() {
        use crate::AdjustmentRule::{
            HiringWithinMeans, OwnerRestart, RestingPrice, SeekingInPlace, StopWithoutPay,
        };
        let rules = [
            HiringWithinMeans,
            SeekingInPlace,
            StopWithoutPay,
            RestingPrice,
            OwnerRestart { outlay_periods: 2 },
        ];
        let bytes = crate::wire::catalog_bytes(&asking(&rules)).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head + 2..head + 4], 5_u16.to_be_bytes());
        // Four tags of one byte, then the fifth tag and its periods.
        assert_eq!(bytes[head + 4..head + 8], [1_u8, 2, 3, 4]);
        assert_eq!(bytes[head + 8], 5_u8);
        assert_eq!(bytes[head + 9..head + 17], 2_u64.to_be_bytes());
    }

    #[test]
    fn adjustments_change_the_digest() {
        use crate::AdjustmentRule::HiringWithinMeans;
        for spare in [false, true] {
            let mut plain = asking(&[]);
            let mut with = asking(&[HiringWithinMeans]);
            for definition in [&mut plain, &mut with] {
                definition
                    .market_clearing
                    .as_mut()
                    .expect("a policy")
                    .plans_from_spare_money = spare;
            }
            assert_ne!(
                digest(&plain).expect("digest"),
                digest(&with).expect("digest")
            );
        }
    }

    #[test]
    fn admission_refuses_a_list_out_of_order_or_twice() {
        use crate::AdjustmentRule::{HiringWithinMeans, RestingPrice, SeekingInPlace};
        assert!(adjustment::refuse_combinations(&[SeekingInPlace, HiringWithinMeans]).is_err());
        assert!(adjustment::refuse_combinations(&[HiringWithinMeans, HiringWithinMeans]).is_err());
        assert!(adjustment::refuse_combinations(&[RestingPrice, HiringWithinMeans]).is_err());
        assert!(adjustment::refuse_combinations(&[
            HiringWithinMeans,
            SeekingInPlace,
            RestingPrice
        ])
        .is_ok());
        assert!(adjustment::refuse_combinations(&[]).is_ok());
    }

    #[test]
    fn admission_refuses_the_stop_rule_without_seekers() {
        use crate::AdjustmentRule::{SeekingInPlace, StopWithoutPay};
        assert!(adjustment::refuse_combinations(&[StopWithoutPay]).is_err());
        assert!(adjustment::refuse_combinations(&[SeekingInPlace, StopWithoutPay]).is_ok());
    }

    #[test]
    fn admission_refuses_a_restart_without_its_rules() {
        use crate::AdjustmentRule::{
            HiringWithinMeans, OwnerRestart, RestingPrice, SeekingInPlace, StopWithoutPay,
        };
        let restart = OwnerRestart { outlay_periods: 1 };
        assert!(adjustment::refuse_combinations(&[restart]).is_err());
        assert!(adjustment::refuse_combinations(&[
            SeekingInPlace,
            StopWithoutPay,
            RestingPrice,
            restart
        ])
        .is_err());
        assert!(adjustment::refuse_combinations(&[
            HiringWithinMeans,
            SeekingInPlace,
            StopWithoutPay,
            restart
        ])
        .is_err());
        assert!(adjustment::refuse_combinations(&[
            HiringWithinMeans,
            SeekingInPlace,
            RestingPrice,
            restart
        ])
        .is_err());
        assert!(adjustment::refuse_combinations(&[
            HiringWithinMeans,
            SeekingInPlace,
            StopWithoutPay,
            RestingPrice,
            restart
        ])
        .is_ok());
    }

    #[test]
    fn admission_refuses_a_restart_of_zero_periods() {
        use crate::AdjustmentRule::{
            HiringWithinMeans, OwnerRestart, RestingPrice, SeekingInPlace, StopWithoutPay,
        };
        let with = |outlay_periods| {
            [
                HiringWithinMeans,
                SeekingInPlace,
                StopWithoutPay,
                RestingPrice,
                OwnerRestart { outlay_periods },
            ]
        };
        assert!(adjustment::refuse_combinations(&with(0)).is_err());
        assert!(adjustment::refuse_combinations(&with(1)).is_ok());
    }

    #[test]
    fn needs_is_the_table_of_the_refusals() {
        use crate::AdjustmentRule::{
            CompaniesPassOn, GoodsStepDown, HiringWithinMeans, OwnerRestart, RestingPrice,
            SeekingInPlace, ServiceStepDownWithSpareCrew, StopWithoutPay,
        };
        let all = [
            HiringWithinMeans,
            SeekingInPlace,
            StopWithoutPay,
            RestingPrice,
            OwnerRestart { outlay_periods: 1 },
            GoodsStepDown,
            CompaniesPassOn,
            ServiceStepDownWithSpareCrew,
        ];
        for rule in all {
            assert_eq!(
                adjustment::refuse_combinations(&[rule]).is_err(),
                !rule.needs().is_empty(),
                "{rule:?} alone"
            );
            // The rule with every rule it needs, and those rules' needs, in the order of the rules.
            let mut list = vec![rule];
            let mut index = 0;
            while index < list.len() {
                let needs = list[index].needs();
                for need in needs {
                    if !crate::adjustment::asks(&list, *need) {
                        list.push(*need);
                    }
                }
                index += 1;
            }
            list.sort();
            assert!(
                adjustment::refuse_combinations(&list).is_ok(),
                "{rule:?} with its needs"
            );
        }
    }

    #[test]
    fn admission_admits_all_eight_rules_together() {
        use crate::AdjustmentRule::{
            CompaniesPassOn, GoodsStepDown, HiringWithinMeans, OwnerRestart, RestingPrice,
            SeekingInPlace, ServiceStepDownWithSpareCrew, StopWithoutPay,
        };
        let all = [
            HiringWithinMeans,
            SeekingInPlace,
            StopWithoutPay,
            RestingPrice,
            OwnerRestart { outlay_periods: 1 },
            GoodsStepDown,
            CompaniesPassOn,
            ServiceStepDownWithSpareCrew,
        ];
        assert!(!refused(asking(&all)), "every rule is built");
        assert!(
            !refused(asking(&[GoodsStepDown])),
            "the step down asks for no other rule"
        );
        assert!(
            !refused(asking(&[CompaniesPassOn])),
            "paying on asks for no other rule"
        );
        assert!(
            !refused(asking(&[ServiceStepDownWithSpareCrew])),
            "a service's step down asks for no other rule"
        );
        assert_eq!(ServiceStepDownWithSpareCrew.tag(), 8);
    }

    #[test]
    fn paying_on_is_admitted_alone_and_after_every_admitted_list_in_tag_order_only() {
        use crate::AdjustmentRule::{
            CompaniesPassOn, GoodsStepDown, HiringWithinMeans, OwnerRestart, RestingPrice,
            SeekingInPlace, StopWithoutPay,
        };
        assert_eq!(CompaniesPassOn.tag(), 7);
        assert_eq!(CompaniesPassOn.needs(), []);
        assert!(adjustment::refuse_combinations(&[CompaniesPassOn]).is_ok());
        let lists: [&[crate::AdjustmentRule]; 4] = [
            &[GoodsStepDown],
            &[HiringWithinMeans, RestingPrice, GoodsStepDown],
            &[
                HiringWithinMeans,
                SeekingInPlace,
                StopWithoutPay,
                RestingPrice,
                OwnerRestart { outlay_periods: 2 },
            ],
            &[
                HiringWithinMeans,
                SeekingInPlace,
                StopWithoutPay,
                RestingPrice,
                OwnerRestart { outlay_periods: 2 },
                GoodsStepDown,
            ],
        ];
        for list in lists {
            let mut after = list.to_vec();
            after.push(CompaniesPassOn);
            assert!(adjustment::refuse_combinations(&after).is_ok(), "{after:?}");
            let mut before = vec![CompaniesPassOn];
            before.extend_from_slice(list);
            assert!(
                adjustment::refuse_combinations(&before).is_err(),
                "{before:?} is out of tag order"
            );
        }
        assert!(
            adjustment::refuse_combinations(&[CompaniesPassOn, CompaniesPassOn]).is_err(),
            "no kind twice"
        );
    }

    #[test]
    fn paying_on_writes_its_tag_after_the_sixth_and_a_catalog_without_it_is_unchanged() {
        use crate::AdjustmentRule::{CompaniesPassOn, GoodsStepDown};
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let without = crate::wire::catalog_bytes(&asking(&[GoodsStepDown])).expect("bytes");
        let with =
            crate::wire::catalog_bytes(&asking(&[GoodsStepDown, CompaniesPassOn])).expect("bytes");
        assert_eq!(with[head..head + 2], 9_u16.to_be_bytes());
        assert_eq!(with[head + 2..head + 4], 2_u16.to_be_bytes());
        assert_eq!(with[head + 4..head + 6], [6_u8, 7]);
        assert_eq!(without[head + 2..head + 4], 1_u16.to_be_bytes());
        assert_eq!(without[head + 4], 6_u8);
        assert_eq!(with[head + 6..], without[head + 5..]);
        let quiet = crate::wire::catalog_bytes(&asking(&[])).expect("bytes");
        assert_ne!(quiet, with);
    }

    #[test]
    fn a_market_policy_is_refused_when_empty_duplicated_unknown_or_missing_a_household_good() {
        let mut empty = base();
        empty.market_clearing = Some(policy(&[]));
        assert!(refused(empty));
        let mut twice = base();
        twice.market_clearing = Some(policy(&[1, 1]));
        assert!(refused(twice));
        let mut unknown = base();
        unknown.market_clearing = Some(policy(&[1, 7]));
        assert!(refused(unknown));
        let mut missing = base();
        missing.market_clearing = Some(policy(&[2]));
        assert!(refused(missing));
    }

    #[test]
    fn place_follows_the_order_of_paying() {
        let order = policy(&[2, 1]);
        assert_eq!(order.place(good(2), unit(2)), Some(0));
        assert_eq!(order.place(good(1), unit(1)), Some(1));
        assert_eq!(order.place(good(1), unit(2)), None);
        assert_eq!(order.place(good(3), unit(3)), None);
    }

    #[test]
    fn a_market_policy_needs_no_company_portfolio() {
        let mut with = base();
        with.market_clearing = Some(policy(&[1]));
        assert!(with.company_portfolios.is_none() && with.company_payouts.is_empty());
        MaterialCatalog::try_new(with).expect("a policy alone is admitted");
    }

    fn want(principal: u8, tier: WantTier, n: u8, units: u64) -> HouseholdWant {
        HouseholdWant {
            principal_id: FinalDemandPrincipalId::from_bytes([principal; 32]),
            tier,
            good_id: good(n),
            unit_id: unit(n),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: units,
            scale_bps: crate::WANT_SCALE_ONE_BPS,
        }
    }

    fn with_wants(wants: Vec<HouseholdWant>) -> MaterialCatalogDefinition {
        let mut definition = base();
        let mut order = policy(&[1, 2]);
        order.household_wants = wants;
        definition.market_clearing = Some(order);
        definition
    }

    #[test]
    fn wants_write_version_seven_and_change_the_digest() {
        let plain = MaterialCatalog::try_new(with_wants(vec![])).expect("valid");
        let rows = vec![
            want(9, WantTier::Comfort, 2, 3),
            want(9, WantTier::Luxury, 2, 1),
        ];
        let wanting = MaterialCatalog::try_new(with_wants(rows)).expect("valid");
        assert_ne!(plain.catalog_digest(), wanting.catalog_digest());
        let bytes = crate::wire::catalog_bytes(&wanting).expect("bytes");
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        let head = b"babylon.material-catalog.v2".len() + 1;
        assert_eq!(bytes[head..head + 2], 7_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 2_u16.to_be_bytes());
        // The body and the market tail are the bytes without wants; the wants tail follows.
        assert_eq!(
            &bytes[head + 2..plain_bytes.len()],
            &plain_bytes[head + 2..]
        );
        let mut tail = 2_u32.to_be_bytes().to_vec();
        for (tier, units) in [(2_u8, 3_u64), (3, 1)] {
            tail.extend_from_slice(&[9; 32]);
            tail.push(tier);
            tail.extend_from_slice(&[2; 32]);
            tail.extend_from_slice(&[2; 32]);
            tail.push(1);
            tail.extend_from_slice(&units.to_be_bytes());
        }
        assert_eq!(tail.len(), 4 + 2 * 106);
        assert_eq!(&bytes[plain_bytes.len()..], tail.as_slice());
    }

    fn asking_spare_money(mut definition: MaterialCatalogDefinition) -> MaterialCatalogDefinition {
        definition
            .market_clearing
            .as_mut()
            .expect("a market policy")
            .plans_from_spare_money = true;
        definition
    }

    #[test]
    fn spare_money_writes_version_eight_before_the_bytes_without_it() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let asking = asking_spare_money(quiet.clone());
        let plain = MaterialCatalog::try_new(quiet).expect("valid");
        let asking = MaterialCatalog::try_new(asking).expect("valid");
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&asking).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 8_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain_bytes[head..]);
    }

    fn asking_market_inputs(
        mut definition: MaterialCatalogDefinition,
    ) -> MaterialCatalogDefinition {
        definition
            .market_clearing
            .as_mut()
            .expect("a market policy")
            .service_inputs_from_the_market = true;
        definition
    }

    #[test]
    fn market_inputs_write_version_fourteen_before_the_bytes_without_them() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let asking = asking_market_inputs(quiet.clone());
        let plain = MaterialCatalog::try_new(quiet).expect("valid");
        let asking = MaterialCatalog::try_new(asking).expect("valid");
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&asking).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 14_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &plain_bytes[head..]);
    }

    #[test]
    fn market_inputs_and_spare_money_write_fourteen_then_eight() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let spare = asking_spare_money(quiet);
        let both = asking_market_inputs(spare.clone());
        let spare = MaterialCatalog::try_new(spare).expect("valid");
        let both = MaterialCatalog::try_new(both).expect("valid");
        let spare_bytes = crate::wire::catalog_bytes(&spare).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&both).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(bytes[head..head + 2], 14_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 8_u16.to_be_bytes());
        assert_eq!(&bytes[head + 2..], &spare_bytes[head..]);
    }

    /// Sets one flag of a market policy.
    type SetFlag = fn(&mut crate::MarketClearingPolicy);

    /// The six flags of PER-379, the flag of PER-380, the advance on equipment, the budget for each need and the
    /// fund before the owners are paid, restocking that moves to other makers, and public accounts that spend their
    /// idle cash, the two rules of the restart, owners who put in wages, machines on order at the opening, and the
    /// merchants' plan with room and with the hours their offer holds back, machines ordered ahead, services
    /// that follow the hours worked, bills between businesses, workplaces' standing orders first, makers who close
    /// the gap in parts, and owners who restart in part, with the version each writes.
    fn equipment_and_growth_flags() -> [(SetFlag, u16); 25] {
        [
            (|policy| policy.equipment_from_free_cash = true, 15),
            (|policy| policy.equipment_from_any_maker = true, 16),
            (|policy| policy.inputs_follow_labour = true, 17),
            (|policy| policy.equipment_paid_at_delivery = true, 18),
            (|policy| policy.equipment_without_opening_ceiling = true, 19),
            (|policy| policy.equipment_from_realized_surplus = true, 20),
            (|policy| policy.public_budgets_follow_receipts = true, 21),
            (|policy| policy.equipment_advance_at_order = true, 22),
            (|policy| policy.households_budget_each_need = true, 23),
            (|policy| policy.equipment_fund_before_payout = true, 24),
            (|policy| policy.restock_moves_to_other_makers = true, 25),
            (|policy| policy.public_budgets_spend_idle_cash = true, 26),
            (|policy| policy.restart_reads_every_supplier = true, 27),
            (
                |policy| policy.restart_prices_unoffered_input_free = true,
                28,
            ),
            (|policy| policy.limits_share_the_margin = true, 30),
            (|policy| policy.owners_put_in_wages = true, 32),
            (|policy| policy.equipment_on_order_at_opening = true, 33),
            (|policy| policy.merchants_plan_room = true, 34),
            (|policy| policy.merchants_plan_held_back = true, 35),
            (|policy| policy.equipment_ordered_ahead = true, 36),
            (|policy| policy.services_follow_hours_worked = true, 37),
            (|policy| policy.bills_between_businesses = true, 38),
            (|policy| policy.services_serve_workplaces_first = true, 39),
            (|policy| policy.makers_close_the_gap_in_parts = true, 43),
            (|policy| policy.owners_restart_in_part = true, 44),
        ]
    }

    #[test]
    fn each_equipment_and_growth_flag_writes_its_version_before_the_bytes_without_it() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let plain = MaterialCatalog::try_new(quiet.clone()).expect("valid");
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let mut digests = vec![plain.catalog_digest()];
        for (set, version) in equipment_and_growth_flags() {
            let mut asking = quiet.clone();
            set(asking.market_clearing.as_mut().expect("a market policy"));
            let asking = MaterialCatalog::try_new(asking).expect("valid");
            let bytes = crate::wire::catalog_bytes(&asking).expect("bytes");
            assert_eq!(bytes[head..head + 2], version.to_be_bytes());
            assert_eq!(&bytes[head + 2..], &plain_bytes[head..]);
            digests.push(asking.catalog_digest());
        }
        digests.sort_unstable();
        digests.dedup();
        assert_eq!(digests.len(), 26, "no flag and each flag give 26 digests");
    }

    #[test]
    fn the_equipment_and_growth_versions_follow_fourteen_in_rising_order() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let spare = asking_spare_money(quiet);
        let mut all = asking_market_inputs(spare.clone());
        for (set, _) in equipment_and_growth_flags() {
            set(all.market_clearing.as_mut().expect("a market policy"));
        }
        let spare = MaterialCatalog::try_new(spare).expect("valid");
        let all = MaterialCatalog::try_new(all).expect("valid");
        let spare_bytes = crate::wire::catalog_bytes(&spare).expect("bytes");
        let bytes = crate::wire::catalog_bytes(&all).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        for (slot, version) in [
            14_u16, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 32, 33, 34, 35, 36,
            37, 38, 39, 43, 44, 8,
        ]
        .into_iter()
        .enumerate()
        {
            let at = head + 2 * slot;
            assert_eq!(bytes[at..at + 2], version.to_be_bytes());
        }
        assert_eq!(&bytes[head + 52..], &spare_bytes[head..]);
    }

    fn process(n: u8) -> ProcessId {
        ProcessId::from_bytes([n; 32])
    }

    /// A market policy over two goods and a process 3 that runs on machines of good 2.
    fn with_machines() -> MaterialCatalogDefinition {
        let mut definition = base();
        definition.market_clearing = Some(policy(&[1, 2]));
        let machine = EquipmentDefinitionId::from_bytes([6; 32]);
        definition.capacity_policy =
            CapacitySupply::Rolling(Box::new(crate::RollingCapacitySupply {
                processes: RollingProcessSupply::Equipment(Box::new(ProductiveEquipment {
                    definitions: vec![crate::EquipmentDefinition {
                        id: machine,
                        equipment_good_id: good(2),
                        equipment_unit_id: unit(2),
                        batches_per_unit_per_period: 1,
                        service_batches_per_unit: 10,
                        installation_labor_unit_id: unit(7),
                        installation_hours_per_unit: 1,
                    }],
                    bindings: vec![crate::EquipmentBinding {
                        process_id: process(3),
                        site_id: SiteId::from_bytes([5; 32]),
                        definition_id: machine,
                    }],
                    installation_inputs: vec![],
                    installation_policies: vec![],
                    investment_policies: vec![],
                    site_turns: vec![],
                })),
                shared: vec![],
            }));
        definition
    }

    /// ADR466 R4: a policy that keeps to its own maker writes version 53 first and its process last, and changes no
    /// byte between.
    #[test]
    fn keeping_to_one_s_own_maker_writes_version_fifty_three_and_a_tail_of_processes() {
        let keeping = |others_only_while_shut, store_less| {
            let mut definition = with_machines();
            let CapacitySupply::Rolling(rows) = &mut definition.capacity_policy else {
                panic!("the catalog runs on machines");
            };
            let RollingProcessSupply::Equipment(equipment) = &mut rows.processes else {
                panic!("the catalog runs on machines");
            };
            equipment.investment_policies.push(crate::InvestmentPolicy {
                process_id: process(3),
                supplier_site_id: SiteId::from_bytes([8; 32]),
                replacement_target_units: 1,
                maximum_installed_units: 1,
                maximum_purchase_per_period: 1,
                expansion_earnings_fraction_bps: 0,
                cash_floor: Currency::from_micro_units(0),
                others_only_while_shut,
            });
            if store_less {
                definition.trades.push(TradeTerms {
                    making_bps: Some(7_586),
                    sells_a_service: true,
                    pay: vec![],
                    sites: vec![SiteId::from_bytes([5; 32])],
                });
            }
            crate::wire::catalog_definition_bytes(&definition).expect("bytes")
        };
        let (plain, kept) = (keeping(false, false), keeping(true, false));
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let tail = 4 + 32;
        assert_eq!(kept[head..head + 2], 53_u16.to_be_bytes());
        assert_eq!(&kept[head + 2..kept.len() - tail], &plain[head..]);
        assert_eq!(&kept[kept.len() - 32..], &process(3).as_bytes()[..]);
        assert_eq!(
            kept[kept.len() - tail..kept.len() - 32],
            1_u32.to_be_bytes()
        );

        // A trade follows every other tail, whether or not any process keeps to its own maker.
        for (own, mut expected) in [(false, plain), (true, kept)] {
            let at = head + if own { 2 } else { 0 };
            expected.splice(at..at, 63_u16.to_be_bytes());
            expected.extend_from_slice(&1_u32.to_be_bytes());
            expected.push(1);
            expected.extend_from_slice(&7_586_u16.to_be_bytes());
            expected.push(1);
            expected.extend_from_slice(&0_u32.to_be_bytes());
            expected.extend_from_slice(&1_u32.to_be_bytes());
            expected.extend_from_slice(&[5; 32]);
            assert_eq!(keeping(own, true), expected);
        }
    }

    fn range(n: u8, d: u16, g: u16, max_steps: u16) -> MechanizationRange {
        MechanizationRange {
            process_id: process(n),
            hours_cut_bps: d,
            cost_cut_bps: g,
            max_steps,
        }
    }

    /// The industry of the machines of `with_machines`: ten at the opening, a tenth to open each step.
    fn industry(opening_units: u64, unlock_share_bps: u16) -> MechanizationIndustry {
        MechanizationIndustry {
            definition_id: EquipmentDefinitionId::from_bytes([6; 32]),
            opening_units,
            unlock_share_bps,
        }
    }

    /// `definition` with the switch set, these ranges, and the industry of its machines where there are ranges.
    fn mechanizing(
        definition: MaterialCatalogDefinition,
        ranges: Vec<MechanizationRange>,
    ) -> MaterialCatalogDefinition {
        let industries = if ranges.is_empty() {
            vec![]
        } else {
            vec![industry(10, 1_000)]
        };
        with_industries(definition, ranges, industries)
    }

    fn with_industries(
        mut definition: MaterialCatalogDefinition,
        ranges: Vec<MechanizationRange>,
        industries: Vec<MechanizationIndustry>,
    ) -> MaterialCatalogDefinition {
        let policy = definition
            .market_clearing
            .as_mut()
            .expect("a market policy");
        policy.mechanize_on_reinvest = true;
        policy.mechanization = ranges;
        policy.mechanization_industries = industries;
        definition
    }

    /// The tail of one range of process 3 (d 1,000, g 200, 13 steps) and the industry of `industry(10, 1_000)`.
    fn mechanization_tail() -> Vec<u8> {
        let mut tail = 1_u32.to_be_bytes().to_vec();
        tail.extend_from_slice(&process(3).as_bytes());
        tail.extend_from_slice(&1_000_u16.to_be_bytes());
        tail.extend_from_slice(&200_u16.to_be_bytes());
        tail.extend_from_slice(&13_u16.to_be_bytes());
        tail.extend_from_slice(&1_u32.to_be_bytes());
        tail.extend_from_slice(&[6; 32]);
        tail.extend_from_slice(&10_u64.to_be_bytes());
        tail.extend_from_slice(&1_000_u16.to_be_bytes());
        tail
    }

    #[test]
    fn the_mechanization_version_follows_every_flag_version_and_its_ranges_end_the_bytes() {
        let plain = MaterialCatalog::try_new(with_machines()).expect("valid");
        let plain_bytes = crate::wire::catalog_bytes(&plain).expect("bytes");
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let tail = mechanization_tail();
        let asking = mechanizing(with_machines(), vec![range(3, 1_000, 200, 13)]);
        let asking = MaterialCatalog::try_new(asking).expect("valid");
        let bytes = crate::wire::catalog_bytes(&asking).expect("bytes");
        assert_eq!(bytes[head..head + 2], 40_u16.to_be_bytes());
        assert_eq!(
            &bytes[head + 2..bytes.len() - tail.len()],
            &plain_bytes[head..]
        );
        assert_eq!(&bytes[bytes.len() - tail.len()..], &tail[..]);
        let mut both = mechanizing(with_machines(), vec![range(3, 1_000, 200, 13)]);
        let policy = both.market_clearing.as_mut().expect("a market policy");
        policy.equipment_ordered_ahead = true;
        policy.services_serve_workplaces_first = true;
        let both = MaterialCatalog::try_new(both).expect("valid");
        let both_bytes = crate::wire::catalog_bytes(&both).expect("bytes");
        assert_eq!(both_bytes[head..head + 2], 36_u16.to_be_bytes());
        assert_eq!(both_bytes[head + 2..head + 4], 39_u16.to_be_bytes());
        assert_eq!(&both_bytes[head + 4..], &bytes[head..]);
        let switch = MaterialCatalog::try_new(mechanizing(with_machines(), vec![])).expect("valid");
        let switch_bytes = crate::wire::catalog_bytes(&switch).expect("bytes");
        assert_eq!(switch_bytes[head..head + 2], 40_u16.to_be_bytes());
        assert_eq!(
            &switch_bytes[head + 2..switch_bytes.len() - 8],
            &plain_bytes[head..]
        );
        assert_eq!(&switch_bytes[switch_bytes.len() - 8..], &[0; 8]);
        let mut digests = vec![
            plain.catalog_digest(),
            asking.catalog_digest(),
            both.catalog_digest(),
            switch.catalog_digest(),
        ];
        digests.sort_unstable();
        digests.dedup();
        assert_eq!(digests.len(), 4);
    }

    #[test]
    fn with_bills_the_mechanization_version_follows_thirty_eight_and_its_ranges_stay_last() {
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let mut billing = with_machines();
        billing
            .market_clearing
            .as_mut()
            .expect("a market policy")
            .bills_between_businesses = true;
        let billing_only = MaterialCatalog::try_new(billing.clone()).expect("valid");
        let billing_bytes = crate::wire::catalog_bytes(&billing_only).expect("bytes");
        assert_eq!(billing_bytes[head..head + 2], 38_u16.to_be_bytes());
        let tail = mechanization_tail();
        let both = mechanizing(billing, vec![range(3, 1_000, 200, 13)]);
        let both = MaterialCatalog::try_new(both).expect("valid");
        let bytes = crate::wire::catalog_bytes(&both).expect("bytes");
        // 38 then 40, in rising version order, then the bytes the billing catalog writes after its 38.
        assert_eq!(bytes[head..head + 2], 38_u16.to_be_bytes());
        assert_eq!(bytes[head + 2..head + 4], 40_u16.to_be_bytes());
        assert_eq!(
            &bytes[head + 4..bytes.len() - tail.len()],
            &billing_bytes[head + 2..]
        );
        // The mechanization ranges and industries stay the very last bytes.
        assert_eq!(&bytes[bytes.len() - tail.len()..], &tail[..]);
        assert_ne!(both.catalog_digest(), billing_only.catalog_digest());
    }

    #[test]
    fn ranges_without_the_switch_are_refused() {
        for (ranges, industries) in [
            (vec![range(3, 1_000, 200, 13)], vec![industry(10, 1_000)]),
            (vec![], vec![industry(10, 1_000)]),
        ] {
            let mut definition = with_industries(with_machines(), ranges, industries);
            definition
                .market_clearing
                .as_mut()
                .expect("a market policy")
                .mechanize_on_reinvest = false;
            assert!(refused(definition));
        }
    }

    #[test]
    fn a_range_for_a_process_without_machines_is_refused() {
        assert!(refused(mechanizing(
            with_machines(),
            vec![range(4, 1_000, 200, 13)]
        )));
        let mut nameplate = base();
        nameplate.market_clearing = Some(policy(&[1, 2]));
        assert!(refused(mechanizing(
            nameplate,
            vec![range(3, 1_000, 200, 13)]
        )));
        // A range whose machines have no industry row.
        assert!(refused(with_industries(
            with_machines(),
            vec![range(3, 1_000, 200, 13)],
            vec![]
        )));
    }

    #[test]
    fn a_range_outside_its_bounds_is_refused() {
        for (d, g, max_steps) in [
            (0, 200, 13),
            (10_000, 200, 13),
            (1_000, 0, 13),
            (1_000, 1_000, 13),
            (1_000, 1_500, 13),
            (1_000, 200, 0),
            (1_000, 200, crate::technique::MAX_MECHANIZATION_STEPS + 1),
        ] {
            assert!(refused(mechanizing(
                with_machines(),
                vec![range(3, d, g, max_steps)]
            )));
        }
        assert!(refused(mechanizing(
            with_machines(),
            vec![range(3, 1_000, 200, 13), range(3, 1_000, 200, 13)]
        )));
        assert!(refused(mechanizing(
            with_machines(),
            vec![range(3, 1_000, 200, 13), range(3, 2_000, 500, 5)]
        )));
        for admitted in [
            range(3, 9_999, 9_998, crate::technique::MAX_MECHANIZATION_STEPS),
            range(3, 2, 1, 1),
        ] {
            assert!(MaterialCatalog::try_new(mechanizing(with_machines(), vec![admitted])).is_ok());
        }
    }

    #[test]
    fn an_industry_outside_its_bounds_is_refused() {
        let ranges = || vec![range(3, 1_000, 200, 13)];
        for industries in [
            vec![industry(0, 1_000)],
            vec![industry(10, 0)],
            vec![industry(10, 10_001)],
            vec![industry(10, 1_000), industry(10, 1_000)],
            vec![MechanizationIndustry {
                definition_id: EquipmentDefinitionId::from_bytes([9; 32]),
                ..industry(10, 1_000)
            }],
        ] {
            assert!(refused(with_industries(
                with_machines(),
                ranges(),
                industries
            )));
        }
        for admitted in [industry(1, 1), industry(u64::MAX, 10_000)] {
            assert!(MaterialCatalog::try_new(with_industries(
                with_machines(),
                ranges(),
                vec![admitted]
            ))
            .is_ok());
        }
    }

    #[test]
    fn market_inputs_change_the_digest() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let plain = MaterialCatalog::try_new(quiet.clone()).expect("valid");
        let asking = MaterialCatalog::try_new(asking_market_inputs(quiet)).expect("valid");
        assert_ne!(plain.catalog_digest(), asking.catalog_digest());
    }

    #[test]
    fn spare_money_changes_the_digest() {
        let mut quiet = base();
        quiet.market_clearing = Some(policy(&[1, 2]));
        let plain = MaterialCatalog::try_new(quiet.clone()).expect("valid");
        let asking = MaterialCatalog::try_new(asking_spare_money(quiet)).expect("valid");
        assert_ne!(plain.catalog_digest(), asking.catalog_digest());
        let rows = vec![want(9, WantTier::Comfort, 2, 3)];
        let plain = MaterialCatalog::try_new(with_wants(rows)).expect("valid");
        let asking = MaterialCatalog::try_new(asking_spare_money(with_wants(vec![want(
            9,
            WantTier::Comfort,
            2,
            3,
        )])))
        .expect("valid");
        assert_ne!(plain.catalog_digest(), asking.catalog_digest());
    }

    #[test]
    fn a_want_is_refused_when_zero_unlisted_twice_or_too_many() {
        assert!(refused(with_wants(vec![want(9, WantTier::Comfort, 2, 0)])));
        let mut unlisted = base();
        unlisted.commodities.push(storable(3));
        let mut order = policy(&[1, 2]);
        order.household_wants = vec![want(9, WantTier::Comfort, 3, 1)];
        unlisted.market_clearing = Some(order);
        assert!(refused(unlisted));
        assert!(refused(with_wants(vec![
            want(9, WantTier::Comfort, 2, 1),
            want(9, WantTier::Comfort, 2, 5),
        ])));
        // One more than the bound, every key distinct.
        let many = (0..=crate::MAX_HOUSEHOLD_WANTS as u64)
            .map(|k| {
                let mut row = want(9, WantTier::Comfort, 2, 1);
                let mut id = [9_u8; 32];
                id[..8].copy_from_slice(&k.to_be_bytes());
                row.principal_id = FinalDemandPrincipalId::from_bytes(id);
                row
            })
            .collect();
        assert!(refused(with_wants(many)));
    }

    fn scaled(bps: u32) -> HouseholdWant {
        let mut row = want(9, WantTier::Luxury, 2, 2);
        row.scale_bps = bps;
        row
    }

    #[test]
    fn a_scale_out_of_range_is_refused() {
        for bps in [0, 1_000_001] {
            assert!(
                matches!(
                    MaterialCatalog::try_new(with_wants(vec![scaled(bps)])),
                    Err(MaterialCircuitError::MarketClearingInvariant)
                ),
                "{bps}"
            );
        }
        for bps in [1, 1_000_000] {
            MaterialCatalog::try_new(with_wants(vec![scaled(bps)])).expect("the scale is admitted");
        }
    }

    #[test]
    fn a_scale_changes_the_catalog_bytes_only_when_used() {
        let bytes = |definition: &MaterialCatalogDefinition| {
            crate::wire::catalog_bytes(definition).expect("bytes")
        };
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        let ones = with_wants(vec![scaled(10_000)]);
        let ones_bytes = bytes(&ones);
        // Wants at 10,000 write the bytes written before the scale existed: version 7 first.
        assert_eq!(ones_bytes[head..head + 2], 7_u16.to_be_bytes());
        let scaled_definition = with_wants(vec![scaled(12_500)]);
        let scaled_bytes = bytes(&scaled_definition);
        assert_eq!(scaled_bytes[head..head + 2], 11_u16.to_be_bytes());
        let mut tail = 1_u32.to_be_bytes().to_vec();
        tail.extend_from_slice(&12_500_u32.to_be_bytes());
        assert!(scaled_bytes.ends_with(&tail));
        assert_eq!(
            scaled_bytes[head + 2..scaled_bytes.len() - tail.len()],
            ones_bytes[head..]
        );
        let other = bytes(&with_wants(vec![scaled(12_501)]));
        assert_ne!(scaled_bytes, other);
        assert_eq!(scaled_bytes.len(), other.len());
        // A block above 1 and a scaled want: version 10, then 11, and the two tails in that order.
        let mut both = shop(40);
        both.market_clearing = scaled_definition.market_clearing.clone();
        let both_bytes = bytes(&both);
        assert_eq!(both_bytes[head..head + 2], 10_u16.to_be_bytes());
        assert_eq!(both_bytes[head + 2..head + 4], 11_u16.to_be_bytes());
        let mut tails = 1_u32.to_be_bytes().to_vec();
        tails.extend_from_slice(&40_u64.to_be_bytes());
        tails.extend_from_slice(&tail);
        assert!(both_bytes.ends_with(&tails));
    }

    #[test]
    fn wants_are_sorted_and_found_by_principal() {
        let catalog = MaterialCatalog::try_new(with_wants(vec![
            want(9, WantTier::Luxury, 2, 1),
            want(4, WantTier::Luxury, 1, 1),
            want(9, WantTier::Comfort, 2, 2),
            want(9, WantTier::Comfort, 1, 2),
        ]))
        .expect("valid");
        let order = catalog.market_clearing.as_ref().expect("a policy");
        let tiers: Vec<_> = order
            .household_wants
            .iter()
            .map(|row| (row.principal_id, row.tier, row.good_id))
            .collect();
        assert!(tiers.windows(2).all(|pair| pair[0] < pair[1]));
        let nine = order.wants_of(FinalDemandPrincipalId::from_bytes([9; 32]));
        assert_eq!(nine.len(), 3);
        assert_eq!(nine[0].tier, WantTier::Comfort);
        assert_eq!(nine[0].good_id, good(1));
        assert_eq!(nine[2].tier, WantTier::Luxury);
        assert_eq!(
            order
                .wants_of(FinalDemandPrincipalId::from_bytes([4; 32]))
                .len(),
            1
        );
        assert_eq!(
            order
                .wants_of(FinalDemandPrincipalId::from_bytes([5; 32]))
                .len(),
            0
        );
    }

    /// A trade whose workplaces store `making_bps`, where every third person is paid half as much again.
    fn trade(sites: &[u8], making_bps: Option<u16>) -> TradeTerms {
        TradeTerms {
            making_bps,
            sells_a_service: false,
            pay: vec![3, 2, 2],
            sites: sites
                .iter()
                .map(|site| SiteId::from_bytes([*site; 32]))
                .collect(),
        }
    }

    /// `base` with sites 1 and 2 placed, and the trades given.
    fn trading(trades: Vec<TradeTerms>) -> MaterialCatalogDefinition {
        MaterialCatalogDefinition {
            site_logistics_nodes: [1, 2]
                .map(|n| SiteLogisticsNode {
                    site_id: SiteId::from_bytes([n; 32]),
                    node_id: LogisticsNodeId::from_bytes([n; 32]),
                })
                .to_vec(),
            trades,
            ..base()
        }
    }

    #[test]
    fn trade_rows_have_their_own_version_before_the_company_body() {
        let catalog = |trades| {
            let mut definition = trading(trades);
            let owner = AccountId::Household(FinalDemandPrincipalId::from_bytes([9; 32]));
            definition.company_payouts = vec![CompanyPayoutPolicy {
                company: crate::CompanyId::from_bytes([3; 32]),
                earnings_bps: 10_000,
                claims: vec![(owner, 1)],
            }];
            definition.company_portfolios = Some(CompanyPortfolioPolicy { money_cost_ppm: 0 });
            let admitted = MaterialCatalog::try_new(definition).expect("valid");
            crate::wire::catalog_bytes(&admitted).expect("bytes")
        };
        let empty = catalog(vec![]);
        let named = catalog(vec![trade(&[1], Some(0))]);
        let head = crate::wire::MATERIAL_CATALOG_DOMAIN_BYTES.len() + 1;
        assert_eq!(empty[head..head + 2], 62_u16.to_be_bytes());
        // Version 60 belongs to storing shares. A trade carries additional fields.
        assert_eq!(named[head..head + 2], 63_u16.to_be_bytes());
        assert!(named[head + 2..].starts_with(&empty[head..]));
    }

    #[test]
    fn a_trades_terms_are_read_by_site_and_written_last() {
        let site = |n| SiteId::from_bytes([n; 32]);
        let whole = MaterialCatalog::try_new(trading(vec![])).expect("valid");
        let catalog =
            MaterialCatalog::try_new(trading(vec![trade(&[2], None), trade(&[1], Some(7_586))]))
                .expect("valid");
        assert_eq!(whole.storing_bps(site(1)), TradeTerms::WHOLE_BPS);
        assert_eq!(catalog.storing_bps(site(1)), 7_586);
        assert_eq!(
            catalog.storing_bps(site(2)),
            TradeTerms::WHOLE_BPS,
            "public provision keeps its hours"
        );
        assert_eq!(catalog.trade_of(site(1)).expect("named").pay, [2, 2, 3]);
        let (plain, bytes) = (
            crate::wire::catalog_bytes(&whole).expect("bytes"),
            crate::wire::catalog_bytes(&catalog).expect("bytes"),
        );
        let mut tail = 2_u32.to_be_bytes().to_vec();
        for (n, making) in [(2_u8, None), (1, Some(7_586_u16))] {
            tail.push(u8::from(making.is_some()));
            tail.extend_from_slice(&making.unwrap_or(0).to_be_bytes());
            tail.push(0);
            for number in [3_u32, 2, 2, 3] {
                tail.extend_from_slice(&number.to_be_bytes());
            }
            tail.extend_from_slice(&1_u32.to_be_bytes());
            tail.extend_from_slice(&[n; 32]);
        }
        assert!(bytes.ends_with(&tail));
        assert_eq!(bytes.len(), plain.len() + tail.len() + 2, "and its version");
        assert_ne!(catalog.catalog_digest(), whole.catalog_digest());
    }

    #[test]
    fn a_trade_names_placed_sites_once_and_pays_everybody_something() {
        let refused = |trades: Vec<TradeTerms>| {
            MaterialCatalog::try_new(trading(trades)).expect_err("refused")
        };
        assert_eq!(
            refused(vec![trade(&[1], Some(10_001))]),
            MaterialCircuitError::ProcessInvariant
        );
        assert_eq!(
            refused(vec![trade(&[3], None)]),
            MaterialCircuitError::ProcessInvariant
        );
        assert_eq!(
            refused(vec![trade(&[], None)]),
            MaterialCircuitError::ProcessInvariant
        );
        let mut unpaid = trade(&[1], None);
        unpaid.pay[1] = 0;
        assert_eq!(
            refused(vec![unpaid]),
            MaterialCircuitError::ProcessInvariant
        );
        assert_eq!(
            refused(vec![trade(&[1], Some(5_000)), trade(&[1, 2], None)]),
            MaterialCircuitError::DuplicateRow
        );
    }
}
