//! What a seller has on offer at a moment of sale: its stock less what it owes, and for a merchant
//! also what its hands and its handling room can pass over.

use crate::inventory::{InventoryKey, InventoryLedger};
use crate::transition::merchant_admission;
use crate::{GoodId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState, SiteId, UnitId};
use std::collections::BTreeMap;

/// What the seller owes to accepted orders: unshipped deliveries and unfilled retail orders.
pub(crate) fn sale_commitments(
    state: &MaterialCircuitState,
) -> Result<InventoryLedger, MaterialCircuitError> {
    let mut rows = InventoryLedger::new();
    for order in &state.orders {
        let quantity = order
            .ordered
            .checked_sub(order.shipped)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        add(
            &mut rows,
            (order.supplier_site_id, order.good_id, order.unit_id),
            quantity,
        )?;
    }
    for order in &state.final_demand_orders {
        let quantity = order
            .ordered
            .checked_sub(order.fulfilled)
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        add(
            &mut rows,
            (order.retailer_site_id, order.good_id, order.unit_id),
            quantity,
        )?;
    }
    Ok(rows)
}

fn add(
    rows: &mut InventoryLedger,
    key: (SiteId, GoodId, UnitId),
    quantity: u64,
) -> Result<(), MaterialCircuitError> {
    let value = rows.entry(key).or_default();
    *value = value
        .checked_add(quantity)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

/// A merchant's hands and room at one moment of sale.
#[derive(Debug, Clone, Copy)]
struct Handling {
    hours: u64,
    grams: u64,
}

/// Tracks, for one moment of sale, what each seller still has on offer.
#[derive(Debug)]
pub(crate) struct Offer<'a> {
    catalog: &'a MaterialCatalog,
    stock: InventoryLedger,
    merchants: BTreeMap<SiteId, Handling>,
    /// The units of each merchant's products still to sell that it keeps hands and room for (ADR409): a merchant
    /// short of either, which uses them where they bring in the most.
    kept: BTreeMap<InventoryKey, u64>,
}

impl<'a> Offer<'a> {
    /// Read the stock, the hours and the room as they stand, less what accepted orders will need.
    ///
    /// # Errors
    /// `EquipmentInvariant` for an order shipped beyond its size, `MerchantInvariant` for an owed
    /// order of a merchant with no handling coefficient, and `Arithmetic` on overflow.
    pub(crate) fn new(
        catalog: &'a MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Self, MaterialCircuitError> {
        let owed = sale_commitments(state)?;
        let mut stock: InventoryLedger = state
            .inventory
            .iter()
            .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
            .collect();
        // A seller that owes more than it holds has nothing on offer; the shortfall is the
        // shipping pass's to share, so the mask stops at zero.
        for (key, pledged) in &owed {
            if let Some(quantity) = stock.get_mut(key) {
                *quantity = quantity.saturating_sub(*pledged);
            }
        }
        let mut merchants = BTreeMap::new();
        for merchant in &catalog.merchants {
            let mut hours = state
                .labor
                .binary_search_by_key(
                    &(state.period, merchant.site_id, merchant.labor_unit_id),
                    |r| (r.period, r.site_id, r.unit_id),
                )
                .map_or(0, |index| state.labor[index].available);
            let mut grams = crate::capacity::shared_available(
                catalog,
                state,
                state.period,
                merchant.capacity_id,
            )?;
            for (&(site, good, unit), &quantity) in &owed {
                if site != merchant.site_id {
                    continue;
                }
                let (needs_hours, needs_grams) =
                    Self::needs(catalog, site, (good, unit), quantity)?;
                hours = hours.saturating_sub(needs_hours);
                grams = grams.saturating_sub(needs_grams);
            }
            merchants.insert(merchant.site_id, Handling { hours, grams });
        }
        Ok(Self {
            catalog,
            stock,
            merchants,
            kept: BTreeMap::new(),
        })
    }

    /// What the seller has of a product, and for a merchant the hours and the grams of room it has left, before
    /// anything is kept.
    pub(crate) fn holds(&self, product: InventoryKey) -> (u64, Option<(u64, u64)>) {
        (
            self.stock.get(&product).copied().unwrap_or(0),
            self.merchants
                .get(&product.0)
                .map(|hands| (hands.hours, hands.grams)),
        )
    }

    /// The merchant keeps the hours and the room of these units of a product from the products it sells before.
    pub(crate) fn keep(&mut self, product: InventoryKey, units: u64) {
        self.kept.insert(product, units);
    }

    /// The merchant has sold this product: what was kept for it is free.
    pub(crate) fn is_sold(&mut self, product: InventoryKey) {
        self.kept.remove(&product);
    }

    /// A merchant's hours and room, less what it keeps for its other products still to sell.
    fn beside_the_others(
        &self,
        product: InventoryKey,
        mut hands: Handling,
    ) -> Result<Handling, MaterialCircuitError> {
        let site = product.0;
        let first = (
            site,
            GoodId::from_bytes([0; 32]),
            UnitId::from_bytes([0; 32]),
        );
        for (key, &units) in self
            .kept
            .range(first..)
            .take_while(|(key, _)| key.0 == site)
        {
            if *key == product {
                continue;
            }
            let (hours, grams) = Self::needs(self.catalog, site, (key.1, key.2), units)?;
            hands.hours = hands.hours.saturating_sub(hours);
            hands.grams = hands.grams.saturating_sub(grams);
        }
        Ok(hands)
    }

    /// The hours and the grams that handling `quantity` of a product takes.
    fn needs(
        catalog: &MaterialCatalog,
        site: SiteId,
        product: (GoodId, UnitId),
        quantity: u64,
    ) -> Result<(u64, u64), MaterialCircuitError> {
        let hours =
            merchant_admission::handling_hours(catalog, site, product.0, product.1, quantity)?;
        let grams = catalog
            .grams_per_unit(product.0, product.1)?
            .checked_mul(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok((hours, grams))
    }

    /// What the seller can sell of this product now, when the sale is handed over as up to `orders`
    /// separate orders (at least one).
    ///
    /// Each order is charged its own handling hours, rounded up. For a handling row of a block of
    /// more than one unit the offer therefore counts the shop's hours less one for each order after
    /// the first: `sum(ceil(q_i x h / u)) <= ceil(sum(q_i) x h / u) + n - 1`, so orders that sum to
    /// what the reduced hours handle never cost more than the hours held. A row of one unit a block
    /// holds nothing back, since its hours are whole and cannot round.
    ///
    /// # Errors
    /// `MerchantInvariant` for a merchant's product with no handling coefficient.
    pub(crate) fn supply(
        &self,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
        orders: u64,
    ) -> Result<u64, MaterialCircuitError> {
        let key: InventoryKey = (site, good, unit);
        let stock = self.stock.get(&key).copied().unwrap_or(0);
        let Some(&hands) = self.merchants.get(&site) else {
            return Ok(stock);
        };
        let hands = self.beside_the_others(key, hands)?;
        Ok(stock.min(self.passed_over(hands, key, orders)?))
    }

    /// The units of a product that these hours and this room pass over as up to `orders` separate orders.
    fn passed_over(
        &self,
        hands: Handling,
        (site, good, unit): InventoryKey,
        orders: u64,
    ) -> Result<u64, MaterialCircuitError> {
        let (_, grams) = Self::needs(self.catalog, site, (good, unit), 1)?;
        let (_, block) = merchant_admission::handling_row(self.catalog, site, good, unit)?;
        let held_back = if block > 1 {
            orders.saturating_sub(1)
        } else {
            0
        };
        let by_hours = merchant_admission::handled_units(
            self.catalog,
            site,
            good,
            unit,
            hands.hours.saturating_sub(held_back),
        )?;
        let by_room = hands
            .grams
            .checked_div(grams)
            .ok_or(MaterialCircuitError::MerchantInvariant)?;
        Ok(by_hours.min(by_room))
    }

    /// Take a sale out of the stock, the hours and the room.
    ///
    /// # Errors
    /// `MarketClearingInvariant` when the sale is more than the seller had on offer.
    pub(crate) fn take(
        &mut self,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        if quantity > self.supply(site, good, unit, 1)? {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        }
        if quantity == 0 {
            return Ok(());
        }
        let stock = self
            .stock
            .get_mut(&(site, good, unit))
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        *stock -= quantity;
        if let Some(hands) = self.merchants.get_mut(&site) {
            let (hours, grams) = Self::needs(self.catalog, site, (good, unit), quantity)?;
            hands.hours -= hours;
            hands.grams -= grams;
        }
        Ok(())
    }
}
