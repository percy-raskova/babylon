//! Dated receipt events joined through authenticated orders and shared opening identities.
use super::history::OrderHistory;
use super::metadata::Metadata;
use super::ProductionProjectionError;

use crate::production_observation::{
    self, Names, ProductionDeliveryEvidence, ProductionDeliveryStage, ProductionEvent, SharedText,
};

use crate::michigan_economy;
use babylon_material_circuit::{OrderId, SiteId, SupplierRoute, SupplierTransport};
use babylon_tick::material_world::MaterialTickReceipts;
use std::panic;
use std::result::Result as StdResult;
use std::thread;
type Result<T> = StdResult<T, ProductionProjectionError>;

fn order_route<'a>(
    metadata: &Metadata<'a>,
    history: &OrderHistory,
    id: OrderId,
) -> Result<&'a SupplierRoute> {
    let order = history
        .deliveries
        .get(&id)
        .ok_or(ProductionProjectionError::State)?;
    let route = *metadata
        .routes
        .get(&(order.buyer, order.supplier, order.good, order.unit))
        .ok_or(ProductionProjectionError::Content)?;
    if route.route_id != order.route {
        return Err(ProductionProjectionError::State);
    }
    Ok(route)
}

/// The events of a period. A country's two halves of them take several seconds each, so they are told side by side;
/// they are numbered in the order of the receipts.
pub(super) fn project_events(
    metadata: &Metadata<'_>,
    history: &OrderHistory,
    receipts: &MaterialTickReceipts,
    digest: [u8; 32],
) -> Result<Vec<ProductionEvent>> {
    let told = Told {
        receipt_digest: michigan_economy::digest_hex(&digest).into(),
        period: receipts.resolve_tick,
    };
    let (sent, received) = thread::scope(|scope| {
        let received =
            scope.spawn(|| told.by(|emit| emit_received(metadata, history, receipts, emit)));
        let sent = told.by(|emit| emit_sent(metadata, history, receipts, emit));
        let received = received
            .join()
            .unwrap_or_else(|panic| panic::resume_unwind(panic));
        (sent, received)
    });
    let mut events = sent?;
    events.extend(received?);
    for (number, event) in events.iter_mut().enumerate() {
        event.id = format!("{}:{number}", told.receipt_digest);
    }
    Ok(events)
}

/// What every event of a period says of it.
struct Told {
    receipt_digest: SharedText,
    period: u64,
}

impl Told {
    /// The events that `emit_all` tells, not numbered yet.
    fn by(
        &self,
        emit_all: impl FnOnce(&mut Telling<'_>) -> Result<()>,
    ) -> Result<Vec<ProductionEvent>> {
        let mut telling = Telling {
            told: self,
            names: Names::default(),
            events: Vec::new(),
        };
        emit_all(&mut telling)?;
        Ok(telling.events)
    }
}

/// Events as they are told, which share the names of what they are about.
struct Telling<'a> {
    told: &'a Told,
    names: Names,
    events: Vec<ProductionEvent>,
}

impl Telling<'_> {
    fn tell(
        &mut self,
        kind: &str,
        subjects: &[SiteId],
        description: String,
        delivery_evidence: Option<ProductionDeliveryEvidence>,
    ) {
        self.events.push(ProductionEvent {
            id: String::new(),
            period: self.told.period,
            subject_site_ids: subjects
                .iter()
                .map(|site| self.names.id(site.as_bytes()))
                .collect(),
            kind: self.names.text(kind),
            description,
            receipt_digest: self.told.receipt_digest.clone(),
            delivery_evidence,
        });
    }
}

/// What was made, sent off and handed over.
fn emit_sent(
    metadata: &Metadata<'_>,
    history: &OrderHistory,
    receipts: &MaterialTickReceipts,
    emit: &mut Telling<'_>,
) -> Result<()> {
    emit_production_events(metadata, receipts, emit)?;
    for dispatch in &receipts.dispatches {
        let route = order_route(metadata, history, dispatch.order_id)?;
        if route.route_id != dispatch.route_id {
            return Err(ProductionProjectionError::State);
        }
        emit_route_event(
            metadata,
            (route, dispatch.order_id),
            "dispatch",
            dispatch.quantity,
            Some(dispatch.final_arrival_period),
            None,
            emit,
        )?;
    }
    emit_local_trade_events(metadata, history, receipts, emit)
}

/// What was lost on the way, and what came in.
fn emit_received(
    metadata: &Metadata<'_>,
    history: &OrderHistory,
    receipts: &MaterialTickReceipts,
    emit: &mut Telling<'_>,
) -> Result<()> {
    for loss in &receipts.losses {
        emit_route_event(
            metadata,
            (
                order_route(metadata, history, loss.order_id)?,
                loss.order_id,
            ),
            "freight loss",
            loss.quantity,
            None,
            None,
            emit,
        )?;
    }
    for arrival in &receipts.arrivals {
        emit_route_event(
            metadata,
            (
                order_route(metadata, history, arrival.order_id)?,
                arrival.order_id,
            ),
            "arrival",
            arrival.quantity,
            None,
            Some(ProductionDeliveryStage::Arrival),
            emit,
        )?;
    }
    for delivery in &receipts.deliveries {
        emit_route_event(
            metadata,
            (
                order_route(metadata, history, delivery.order_id)?,
                delivery.order_id,
            ),
            "delivery",
            delivery.quantity,
            None,
            Some(ProductionDeliveryStage::Delivery),
            emit,
        )?;
    }
    for realization in &receipts.realizations {
        emit_route_event(
            metadata,
            (
                order_route(metadata, history, realization.order_id)?,
                realization.order_id,
            ),
            "quantity realization",
            realization.quantity,
            None,
            Some(ProductionDeliveryStage::QuantityRealization),
            emit,
        )?;
    }
    Ok(())
}

fn emit_production_events(
    metadata: &Metadata<'_>,
    receipts: &MaterialTickReceipts,
    emit: &mut Telling<'_>,
) -> Result<()> {
    for production in &receipts.production {
        let (site, _, recipe) = metadata
            .processes
            .get(&production.process_id)
            .ok_or(ProductionProjectionError::Content)?;
        if site.site_id != production.site_id {
            return Err(ProductionProjectionError::State);
        }
        let good = metadata.good(recipe.output.good_id, recipe.output.unit_id)?;
        let quantity = production
            .produced_batches
            .checked_mul(recipe.output.quantity)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        emit.tell(
            "production",
            &[site.site_id],
            format!(
                "{}: {} of {} planned batches made. {}: {}.",
                site.label,
                production_observation::grouped(production.produced_batches),
                production_observation::grouped(production.planned_batches),
                good.label,
                production_observation::grouped(quantity),
            ),
            None,
        );
    }
    Ok(())
}

fn emit_local_trade_events(
    metadata: &Metadata<'_>,
    history: &OrderHistory,
    receipts: &MaterialTickReceipts,
    emit: &mut Telling<'_>,
) -> Result<()> {
    for transfer in &receipts.local_transfers {
        let route = order_route(metadata, history, transfer.order_id)?;
        if !matches!(route.transport_kind, SupplierTransport::Local)
            || (
                transfer.supplier_site_id,
                transfer.buyer_site_id,
                transfer.good_id,
                transfer.unit_id,
            ) != (
                route.supplier_site_id,
                route.buyer_site_id,
                route.good_id,
                route.unit_id,
            )
        {
            return Err(ProductionProjectionError::State);
        }
        emit_route_event(
            metadata,
            (route, transfer.order_id),
            "local transfer",
            transfer.quantity,
            None,
            None,
            emit,
        )?;
    }
    for fulfillment in &receipts.local_fulfillments {
        let order = &history
            .final_orders
            .get(&fulfillment.order_id)
            .ok_or(ProductionProjectionError::State)?
            .order;
        let retailer = metadata.site(order.retailer_site_id)?;
        let good = metadata.good(order.good_id, order.unit_id)?;
        if (
            fulfillment.retailer_site_id,
            fulfillment.demand_principal_id,
            fulfillment.good_id,
            fulfillment.unit_id,
        ) != (
            retailer.site_id,
            order.demand_principal_id,
            good.good_id,
            good.unit_id,
        ) {
            return Err(ProductionProjectionError::State);
        }
        emit.tell("end-buyer fulfillment", &[retailer.site_id], format!(
            "{}: {} {} {} delivered to local end buyers; consumption and payment have separate receipts.",
            retailer.label, fulfillment.quantity, good.unit_label, good.label,
        ), None);
    }
    Ok(())
}

fn emit_route_event(
    metadata: &Metadata<'_>,
    (route, order_id): (&SupplierRoute, OrderId),
    kind: &str,
    quantity: u64,
    arrival: Option<u64>,
    stage: Option<ProductionDeliveryStage>,
    emit: &mut Telling<'_>,
) -> Result<()> {
    let supplier = metadata.site(route.supplier_site_id)?;
    let buyer = metadata.site(route.buyer_site_id)?;
    let good = metadata.good(route.good_id, route.unit_id)?;
    let suffix = arrival.map_or_else(String::new, |period| format!(" Arrival period {period}."));
    let names = &mut emit.names;
    let evidence = stage.map(|stage| ProductionDeliveryEvidence {
        supplier_relation_id: names.id(super::routes::relation_digest((
            route.buyer_site_id,
            route.supplier_site_id,
            route.good_id,
            route.unit_id,
        ))),
        stage,
        order_id: names.id(order_id.as_bytes()),
        route_id: names.id(route.route_id.as_bytes()),
        good_id: names.id(good.good_id.as_bytes()),
        unit_id: names.id(good.unit_id.as_bytes()),
        quantity,
    });
    emit.tell(
        kind,
        &[supplier.site_id, buyer.site_id],
        format!(
            "{} -> {}: {quantity} {} {} {kind}.{suffix}",
            supplier.label, buyer.label, good.unit_label, good.label
        ),
        evidence,
    );
    Ok(())
}
