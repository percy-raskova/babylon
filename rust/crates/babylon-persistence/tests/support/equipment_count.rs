//! Equipment orders of the rebuilt country (PER-379), read after each close and never asserted: the money the
//! buyers of the counties and of every other place have paid into the purchase reserve, and what the makers of
//! equipment were asked for, sent and hold. Every figure is a sum over the engine's own state and receipts. Whole
//! numbers; ordered sets only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_circuit;
use babylon_material_circuit::{
    GoodId, MaterialCatalog, MaterialCircuitState, OrderId, OutboundOrderId, ProcessId, SiteId,
    UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the print keeps from the catalog: the goods that are equipment, and the sites that make them.
pub struct EquipmentFacts {
    goods: BTreeSet<(GoodId, UnitId)>,
    makers: BTreeSet<(SiteId, GoodId, UnitId)>,
    /// The most machines each buying process may hold (`maximum_installed_units`, sized at the opening).
    most_installed: BTreeMap<ProcessId, u64>,
}

/// The equipment figures of one close.
pub struct EquipmentClose {
    /// Money paid in by every buyer and not yet paid out to a seller, micros.
    pub reserve: i128,
    /// Of it, on orders for equipment.
    pub equipment_reserve: i128,
    /// Orders for equipment that are not yet wholly sent.
    pub waiting_orders: u64,
    /// Units of equipment ordered and not yet sent.
    pub waiting_units: u128,
    /// Units of equipment sent in the period, by route and by hand.
    pub sent_units: u128,
    /// Units of equipment in the stock of the sites that make it.
    pub stock_units: u128,
    /// Units admitted by the period's investment decisions.
    pub admitted_units: u128,
    /// Buying processes whose installed machines are at or above the most their policy lets them hold, and
    /// all buying processes.
    pub at_most_installed: (usize, usize),
}

impl EquipmentFacts {
    /// Read the equipment goods and their makers from the compiled catalog.
    pub fn read(catalog: &MaterialCatalog) -> Self {
        let goods: BTreeSet<(GoodId, UnitId)> = catalog
            .equipment_content()
            .map(|content| {
                content
                    .definitions
                    .iter()
                    .map(|row| (row.equipment_good_id, row.equipment_unit_id))
                    .collect()
            })
            .unwrap_or_default();
        let makers = catalog
            .process_outputs
            .iter()
            .filter(|row| goods.contains(&(row.good_id, row.unit_id)))
            .map(|row| (row.site_id, row.good_id, row.unit_id))
            .collect();
        let most_installed = catalog
            .equipment_content()
            .map(|content| {
                content
                    .investment_policies
                    .iter()
                    .map(|row| (row.process_id, row.maximum_installed_units))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            goods,
            makers,
            most_installed,
        }
    }

    /// The figures of the close just stepped.
    pub fn close(&self, state: &MaterialCircuitState, stepped: &BenchPeriod) -> EquipmentClose {
        let orders: BTreeSet<OrderId> = state
            .orders
            .iter()
            .filter(|row| self.goods.contains(&(row.good_id, row.unit_id)))
            .map(|row| row.order_id)
            .collect();
        let mut close = EquipmentClose {
            reserve: 0,
            equipment_reserve: 0,
            waiting_orders: 0,
            waiting_units: 0,
            sent_units: 0,
            stock_units: 0,
            admitted_units: 0,
            at_most_installed: (0, self.most_installed.len()),
        };
        let mut installed = BTreeMap::<ProcessId, u64>::new();
        for cohort in &state.capacity_reservations.equipment.cohorts {
            *installed.entry(cohort.process_id).or_default() += cohort.units;
        }
        close.at_most_installed.0 = self
            .most_installed
            .iter()
            .filter(|(process, most)| installed.get(*process).copied().unwrap_or(0) >= **most)
            .count();
        for purchase in economy_health::economy(state).book.purchases() {
            let reserved = purchase
                .reserved_amount()
                .expect("a valid purchase reserve")
                .micro_units();
            close.reserve += reserved;
            if matches!(purchase.order, OutboundOrderId::Delivery(id) if orders.contains(&id)) {
                close.equipment_reserve += reserved;
            }
        }
        for row in &state.orders {
            if orders.contains(&row.order_id) && row.ordered > row.shipped {
                close.waiting_orders += 1;
                close.waiting_units += u128::from(row.ordered - row.shipped);
            }
        }
        // An order sent whole and delivered in the same close may be gone from the state, so the period's
        // sendings are matched by the good of a hand-over and by the order of a routed lot still in the state.
        for sent in &stepped.receipts.dispatches {
            if orders.contains(&sent.order_id) {
                close.sent_units += u128::from(sent.quantity);
            }
        }
        for sent in &stepped.receipts.local_transfers {
            if self.goods.contains(&(sent.good_id, sent.unit_id)) {
                close.sent_units += u128::from(sent.quantity);
            }
        }
        for row in &state.inventory {
            if self
                .makers
                .contains(&(row.site_id, row.good_id, row.unit_id))
            {
                close.stock_units += u128::from(row.quantity);
            }
        }
        for receipt in &stepped.receipts.investment {
            close.admitted_units += u128::from(receipt.admitted_units);
        }
        close
    }
}

impl EquipmentClose {
    /// One line of the count's print.
    pub fn line(&self) -> String {
        format!(
            "purchase reserve {} and of it on equipment orders {} (thousand millions of dollars); equipment units admitted {}, waiting unsent {} on {} orders, sent {}, in the makers' stock {}; buying processes at the most machines they may hold {} of {}",
            money_circuit::bn(self.reserve),
            money_circuit::bn(self.equipment_reserve),
            self.admitted_units,
            self.waiting_units,
            self.waiting_orders,
            self.sent_units,
            self.stock_units,
            self.at_most_installed.0,
            self.at_most_installed.1,
        )
    }
}
