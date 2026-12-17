//! Business procurement: what this workplace's site bought in the committed
//! period.
//!
//! One card over `site_procurement_for_frame`. The read is two steps because
//! the procurement rows hang off an authenticated material cursor: the card
//! first authenticates the exact committed frame through
//! `snapshot_with_cursor`, keeps the cursor it returns, and then reads the
//! committed frame's procurement rows through that cursor. The snapshot is
//! never card content. Rows keep the returned order and exact quantities; a
//! period that recorded nothing says so, and it never renders an invented
//! zero.

use babylon_persistence::observer_reader::{
    CommodityOutcome, EarlierOrderDelivery, SiteProcurementOrder, SiteProcurementReading,
};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What did this site procure in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-procurement");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line at the foundation, where no committed tick identity exists.
const FOUNDATION: &str = "Procurement reads begin with the first committed period.";

/// The honest line when the authenticated read carries no material frame this
/// view may read; it never stands in for an empty period.
const NO_MATERIAL_FRAME: &str =
    "This view holds no material procurement frame for the committed period.";

/// The honest line when the committed period recorded no procurement.
const NO_PROCUREMENT: &str = "The committed period recorded no procurement for the bound site.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One authenticated frame and one typed cursor read; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let Some(tick_hash) = request.tick_hash else {
        return CardOutcome::Missing(FOUNDATION.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    // The snapshot authenticates campaign, period, foundation and tick
    // identity and returns the cursor those checks admitted; it is not content.
    let mut cursor = None;
    if let Err(error) = reader.snapshot_with_cursor(request.campaign, request.tick, &mut cursor) {
        return CardOutcome::Refused(error.to_string());
    }
    let Some(cursor) = cursor.as_ref() else {
        return CardOutcome::Missing(NO_MATERIAL_FRAME.to_owned());
    };
    match cursor.site_procurement_for_frame(
        request.campaign,
        request.tick,
        site,
        request.foundation,
        tick_hash,
    ) {
        Ok(reading) => reading_outcome(&reading),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The reading's own rows, or the honest line when it recorded nothing.
#[must_use]
fn reading_outcome(reading: &SiteProcurementReading) -> CardOutcome {
    let rows = compose(reading);
    if rows.is_empty() {
        CardOutcome::Missing(NO_PROCUREMENT.to_owned())
    } else {
        CardOutcome::Rows(rows)
    }
}

/// Pure composition: the reading's rows in returned order, goods orders then
/// service receipts then arrivals from earlier orders, with exact quantities.
#[must_use]
pub(crate) fn compose(reading: &SiteProcurementReading) -> Vec<Vec<DossierSegment>> {
    let mut rows =
        Vec::with_capacity(reading.new_orders.len() * 2 + reading.earlier_deliveries.len());
    for order in &reading.new_orders {
        rows.push(order_head_row(order));
        rows.push(order_funding_row(order));
    }
    for delivery in &reading.earlier_deliveries {
        rows.push(delivery_row(delivery));
    }
    rows
}

/// The commodity, unit, requested, funded and settled quantities of one order.
fn order_head_row(order: &SiteProcurementOrder) -> Vec<DossierSegment> {
    vec![
        label(heading(order.quantities.outcome)),
        label("  "),
        value(order.good.clone()),
        label(format!(" ({})", order.unit)),
        separator(),
        label("requested "),
        value(human_numbers::grouped(u128::from(
            order.quantities.requested,
        ))),
        separator(),
        label("funded "),
        value(human_numbers::grouped(u128::from(order.quantities.funded))),
        separator(),
        label(settled_label(order.quantities.outcome)),
        value(human_numbers::grouped(u128::from(
            order.quantities.delivered,
        ))),
    ]
}

/// The money committed to one order and its outcome at the committed close.
fn order_funding_row(order: &SiteProcurementOrder) -> Vec<DossierSegment> {
    let mut row = vec![
        label("  price "),
        value(human_numbers::currency(order.unit_price.micro_units())),
        label(format!("/{}", order.unit)),
        separator(),
        label("reserved "),
        value(human_numbers::currency(order.reserved_micros)),
    ];
    match order.quantities.outcome {
        CommodityOutcome::Goods {
            awaiting_dispatch,
            in_transit,
            lost,
        } => {
            row.extend([
                separator(),
                label("awaiting dispatch "),
                value(human_numbers::grouped(u128::from(awaiting_dispatch))),
                separator(),
                label("in transit "),
                value(human_numbers::grouped(u128::from(in_transit))),
                separator(),
                label("freight loss "),
                value(human_numbers::grouped(u128::from(lost))),
            ]);
        }
        CommodityOutcome::Service { expired } => {
            row.extend([
                separator(),
                label("expired "),
                value(human_numbers::grouped(u128::from(expired))),
            ]);
        }
    }
    row
}

/// One supplier total delivered in the period against earlier orders.
fn delivery_row(delivery: &EarlierOrderDelivery) -> Vec<DossierSegment> {
    vec![
        label("Arrived  "),
        value(delivery.good.clone()),
        label(format!(" ({})", delivery.unit)),
        separator(),
        label("delivered "),
        value(human_numbers::grouped(u128::from(delivery.delivered))),
        label("  from earlier orders"),
    ]
}

/// The row heading of the commodity kind this order settled as.
fn heading(outcome: CommodityOutcome) -> &'static str {
    match outcome {
        CommodityOutcome::Goods { .. } => "Goods",
        CommodityOutcome::Service { .. } => "Service",
    }
}

/// The returned settled-quantity label: goods are delivered, services performed.
fn settled_label(outcome: CommodityOutcome) -> &'static str {
    match outcome {
        CommodityOutcome::Goods { .. } => "delivered ",
        CommodityOutcome::Service { .. } => "performed ",
    }
}

/// De-emphasized field name.
fn label(text: impl Into<String>) -> DossierSegment {
    DossierSegment {
        text: text.into(),
        tone: DossierTone::BoneDim,
    }
}

/// Primary returned value.
fn value(text: impl Into<String>) -> DossierSegment {
    DossierSegment {
        text: text.into(),
        tone: DossierTone::Bone,
    }
}

/// ASCII field separator; the card font carries no middle-dot glyph.
fn separator() -> DossierSegment {
    DossierSegment {
        text: " | ".to_owned(),
        tone: DossierTone::Gold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{OrderId, SiteId};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::{
        ObserverVisibility, ProcurementQuantities, StockPosition,
    };
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    fn goods_order() -> SiteProcurementOrder {
        SiteProcurementOrder {
            order_id: OrderId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            good: "Machine tools".to_owned(),
            unit: "unit".to_owned(),
            quantities: ProcurementQuantities {
                requested: 20,
                funded: 16,
                delivered: 6,
                outcome: CommodityOutcome::Goods {
                    awaiting_dispatch: 8,
                    in_transit: 1,
                    lost: 1,
                },
            },
            unit_price: money(1_250_000),
            reserved_micros: 20_000_000,
            stock_position: Some(StockPosition {
                on_hand: 3,
                outstanding_inbound: 4,
                target: 30,
            }),
        }
    }

    fn service_order() -> SiteProcurementOrder {
        SiteProcurementOrder {
            order_id: OrderId::from_bytes([3; 32]),
            supplier_site_id: SiteId::from_bytes([5; 32]),
            good: "Repairs".to_owned(),
            unit: "hour".to_owned(),
            quantities: ProcurementQuantities {
                requested: 20,
                funded: 14,
                delivered: 3,
                outcome: CommodityOutcome::Service { expired: 11 },
            },
            unit_price: money(400_000),
            reserved_micros: 5_600_000,
            stock_position: None,
        }
    }

    fn earlier_delivery() -> EarlierOrderDelivery {
        EarlierOrderDelivery {
            supplier_site_id: SiteId::from_bytes([2; 32]),
            good: "Timber".to_owned(),
            unit: "board".to_owned(),
            delivered: 34,
        }
    }

    fn reading() -> SiteProcurementReading {
        SiteProcurementReading {
            new_orders: vec![goods_order(), service_order()],
            earlier_deliveries: vec![earlier_delivery()],
        }
    }

    fn empty_reading() -> SiteProcurementReading {
        SiteProcurementReading {
            new_orders: Vec::new(),
            earlier_deliveries: Vec::new(),
        }
    }

    fn request() -> CardRequest {
        CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn compose_keeps_returned_row_order_and_exact_quantities() {
        let rows = compose(&reading());
        assert_eq!(rows.len(), 5);
        assert_eq!(
            row_text(&rows[0]),
            "Goods  Machine tools (unit) | requested 20 | funded 16 | delivered 6",
        );
        assert_eq!(
            row_text(&rows[1]),
            "  price $1.25/unit | reserved $20.00 | awaiting dispatch 8 | in transit 1 | freight loss 1",
        );
        assert_eq!(
            row_text(&rows[2]),
            "Service  Repairs (hour) | requested 20 | funded 14 | performed 3",
        );
        assert_eq!(
            row_text(&rows[3]),
            "  price $0.40/hour | reserved $5.60 | expired 11",
        );
        assert_eq!(
            row_text(&rows[4]),
            "Arrived  Timber (board) | delivered 34  from earlier orders",
        );
    }

    #[test]
    fn compose_rows_stay_ascii_with_pipe_separators() {
        for row in compose(&reading()) {
            let text = row_text(&row);
            assert!(text.is_ascii(), "card rows stay ASCII: {text}");
            assert!(!text.contains('\u{00b7}'), "no middle dot: {text}");
        }
    }

    #[test]
    fn a_reading_with_no_rows_is_missing_not_an_empty_table() {
        match reading_outcome(&empty_reading()) {
            CardOutcome::Missing(reason) => assert_eq!(reason, NO_PROCUREMENT),
            other => panic!("expected an honest missing period, got {other:?}"),
        }
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "No economy site is published for this workplace in this view at the committed period."
            ),
            other => panic!("expected a missing binding, got {other:?}"),
        }
    }

    #[test]
    fn render_at_the_foundation_reports_where_procurement_begins() {
        let request = CardRequest {
            tick: 0,
            tick_hash: None,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(reason, FOUNDATION),
            other => panic!("expected the foundation line, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_observer_credential_is_a_named_refusal_not_content() {
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        match render(&request()) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_known_credential_refuses_without_inventing_content() {
        let known = EnvVarGuard::lock("BABYLON_READER_DSN");
        known.remove();
        let request = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        match render(&request) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }
}
