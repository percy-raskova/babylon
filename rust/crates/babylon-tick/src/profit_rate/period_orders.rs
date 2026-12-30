//! The ledger's view of a closed period, and which order paid for what reached a household.

use super::reading::ProfitRateError;
use babylon_material_circuit::{
    LocalRetailFulfillmentReceipt, MaterialCircuitState, MaterialCircuitTransition,
    OutboundOrderId, ServicePerformanceReceipt,
};
use babylon_recorded_labor::{Handed, LaborReceiptFamily, PeriodView, ReceiptView};

/// The period's receipts that name the order behind a hand-over to a household.
#[derive(Clone, Copy)]
pub(super) struct Orders<'a> {
    pub(super) fulfillments: &'a [LocalRetailFulfillmentReceipt],
    pub(super) services: &'a [ServicePerformanceReceipt],
}

/// The order whose money paid for what a hand-over brought to a household: its receipt's own.
pub(super) fn order_of(
    orders: Orders<'_>,
    handed: &Handed,
) -> Result<OutboundOrderId, ProfitRateError> {
    let ordinal = handed.receipt.ordinal;
    match handed.receipt.family {
        LaborReceiptFamily::LocalFulfillments => orders
            .fulfillments
            .get(ordinal)
            .map(|row| OutboundOrderId::LocalFinalDemand(row.order_id)),
        LaborReceiptFamily::ServicePerformance => orders
            .services
            .get(ordinal)
            .map(|row| OutboundOrderId::Service(row.order_id)),
        _ => None,
    }
    .ok_or(ProfitRateError::Unordered)
}

/// The view of the period: the state before, the transition's own receipts, no agency.
pub(super) fn view_of<'a>(
    before: &'a MaterialCircuitState,
    transition: &'a MaterialCircuitTransition,
) -> PeriodView<'a> {
    PeriodView {
        period: before.period,
        before,
        after: &transition.state,
        receipts: ReceiptView {
            aid: &transition.aid,
            collections: &transition.collections,
            agency: &[],
            installation: &transition.installation,
            equipment_wear: &transition.equipment_wear,
            maintenance: transition.maintenance.as_ref(),
            production: &transition.production,
            adjustments: &transition.adjustments,
            dispatches: &transition.dispatches,
            losses: &transition.losses,
            arrivals: &transition.arrivals,
            handling: &transition.handling,
            local_fulfillments: &transition.local_fulfillments,
            local_transfers: &transition.local_transfers,
            procurement: &transition.procurement,
            service_outputs: &transition.service_outputs,
            service_performance: &transition.service_performance,
            household_services: &transition.household_services,
            household_wants: &transition.household_wants,
            household_consumption: &transition.household_consumption,
            common_harvests: babylon_material_circuit::common_harvests_of(&transition.orders),
        },
    }
}
