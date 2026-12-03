//! Equipment orders of the rebuilt country (PER-379), read after each close and never asserted: the money the
//! buyers of the counties and of every other place have paid into the purchase reserve, and what the makers of
//! equipment were asked for, sent and hold. Every figure is a sum over the engine's own state and receipts. Whole
//! numbers; ordered sets only.
use super::country_bench::BenchPeriod;
use super::economy_health;
use super::money_circuit;
use babylon_material_circuit::{
    GoodId, InstallationTarget, MaterialCatalog, MaterialCircuitState, OrderId, OutboundOrderId,
    ProcessId, SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the print keeps from the catalog: the goods that are equipment, and the sites that make them.
pub struct EquipmentFacts {
    goods: BTreeSet<(GoodId, UnitId)>,
    makers: BTreeSet<(SiteId, GoodId, UnitId)>,
    /// The most machines each buying process may hold (`maximum_installed_units`, sized at the opening).
    most_installed: BTreeMap<ProcessId, u64>,
    /// By buying process, the batches a machine runs in a period and the machines its policy replaces up to.
    buying: BTreeMap<ProcessId, (u64, u64)>,
    /// By installing process, the batches a machine runs and the machines its policy installs whatever the
    /// plan; none for a policy of a fixed target.
    installing: BTreeMap<ProcessId, (u64, u64)>,
    /// The processes that have ordered past their plan's need at any close so far.
    ordered_past: BTreeSet<ProcessId>,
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
    /// Machines installed, and machines in installation.
    pub installed_units: (u128, u128),
    /// Buying processes whose plan is some batches and no fewer than their machines' nameplate runs, and whose
    /// output on hand above accepted orders is within the buffer, as the investment receipts give them. The
    /// engine reads the service a cohort has left as well, which a receipt does not carry.
    pub at_bound_and_sold: usize,
    /// Of them, those whose earnings budget pays for one machine at the price of their order's maker, and
    /// those whose free cash does.
    pub of_them_with_means: (usize, usize),
    /// Buying processes admitted units that take what they hold and have coming past what their plan needs:
    /// at this close, and at any close so far.
    pub ordered_past_plan: (usize, usize),
    /// Installing processes whose target stood above their plan's, and the units they started.
    pub installed_past_plan: (usize, u128),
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
        let mut per_unit = BTreeMap::<ProcessId, u64>::new();
        let (mut buying, mut installing) = (BTreeMap::new(), BTreeMap::new());
        if let Some(content) = catalog.equipment_content() {
            for binding in &content.bindings {
                if let Some(definition) = content
                    .definitions
                    .iter()
                    .find(|row| row.id == binding.definition_id)
                {
                    per_unit.insert(binding.process_id, definition.batches_per_unit_per_period);
                }
            }
            for row in &content.investment_policies {
                if let Some(&batches) = per_unit.get(&row.process_id) {
                    buying.insert(row.process_id, (batches, row.replacement_target_units));
                }
            }
            for row in &content.installation_policies {
                if let (Some(&batches), InstallationTarget::ProductionPlan { replacement_units }) =
                    (per_unit.get(&row.process_id), row.target)
                {
                    installing.insert(row.process_id, (batches, replacement_units));
                }
            }
        }
        Self {
            goods,
            makers,
            most_installed,
            buying,
            installing,
            ordered_past: BTreeSet::new(),
        }
    }

    /// The machines installed in a state.
    pub fn installed(state: &MaterialCircuitState) -> u128 {
        state
            .capacity_reservations
            .equipment
            .cohorts
            .iter()
            .map(|cohort| u128::from(cohort.units))
            .sum()
    }

    /// The figures of the close just stepped.
    pub fn close(&mut self, state: &MaterialCircuitState, stepped: &BenchPeriod) -> EquipmentClose {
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
            installed_units: (
                Self::installed(state),
                state
                    .capacity_reservations
                    .equipment
                    .pending
                    .iter()
                    .map(|row| u128::from(row.units))
                    .sum(),
            ),
            at_bound_and_sold: 0,
            of_them_with_means: (0, 0),
            ordered_past_plan: (0, 0),
            installed_past_plan: (0, 0),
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
        self.decisions(&mut close, stepped);
        close
    }

    /// What the period's investment and installation decisions add to the figures.
    fn decisions(&mut self, close: &mut EquipmentClose, stepped: &BenchPeriod) {
        for receipt in &stepped.receipts.investment {
            close.admitted_units += u128::from(receipt.admitted_units);
            let Some(&(batches, replaced)) = self.buying.get(&receipt.process_id) else {
                continue;
            };
            let plan = receipt.captured_plan_batches;
            if plan > 0
                && plan >= receipt.installed_units.saturating_mul(batches)
                && receipt
                    .output_stock
                    .saturating_sub(receipt.accepted_output_orders)
                    <= receipt.output_buffer
            {
                close.at_bound_and_sold += 1;
                close.of_them_with_means.0 +=
                    usize::from(receipt.earnings_budget >= receipt.unit_price);
                close.of_them_with_means.1 += usize::from(receipt.free_cash >= receipt.unit_price);
            }
            let held = receipt.installed_units
                + receipt.pending_units
                + receipt.on_hand_units
                + receipt.outstanding_inbound_units;
            if receipt.admitted_units > 0
                && held + receipt.admitted_units > plan.div_ceil(batches).max(replaced)
            {
                close.ordered_past_plan.0 += 1;
                self.ordered_past.insert(receipt.process_id);
            }
        }
        close.ordered_past_plan.1 = self.ordered_past.len();
        for decision in &stepped.receipts.installation_decisions {
            if let Some(&(batches, replaced)) = self.installing.get(&decision.process_id) {
                let plans = decision
                    .captured_plan_batches
                    .div_ceil(batches)
                    .max(replaced);
                if decision.target_units > plans {
                    close.installed_past_plan.0 += 1;
                    close.installed_past_plan.1 += u128::from(decision.started_units);
                }
            }
        }
    }
}

impl EquipmentClose {
    /// One line of the count's print.
    pub fn line(&self) -> String {
        format!(
            "purchase reserve {} and of it on equipment orders {} (thousand millions of dollars); equipment units admitted {}, waiting unsent {} on {} orders, sent {}, in the makers' stock {}; buying processes at the most machines they may hold {} of {}; machines installed {} and in installation {}; buying processes at their bound with output sold {} and of them with an earnings budget of one machine {} and with free cash of one {}; ordering past their plan's need {} at this close and {} so far; installing past their plan's need {}, starting {} units",
            money_circuit::bn(self.reserve),
            money_circuit::bn(self.equipment_reserve),
            self.admitted_units,
            self.waiting_units,
            self.waiting_orders,
            self.sent_units,
            self.stock_units,
            self.at_most_installed.0,
            self.at_most_installed.1,
            self.installed_units.0,
            self.installed_units.1,
            self.at_bound_and_sold,
            self.of_them_with_means.0,
            self.of_them_with_means.1,
            self.ordered_past_plan.0,
            self.ordered_past_plan.1,
            self.installed_past_plan.0,
            self.installed_past_plan.1,
        )
    }
}
