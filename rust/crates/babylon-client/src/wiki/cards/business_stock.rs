//! Business stock: what this workplace's site holds at the committed period.
//!
//! One card over the committed observer snapshot: the read must be the exact
//! committed observation the page shows, and the rows keep the published
//! stock order with exact grouped quantities. An absent site row and an empty
//! inventory say what is missing; they never render invented stock.

use babylon_material_circuit::SiteId;
use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use babylon_persistence::production_observation::ProductionStock;
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What stock does this site hold at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-stock");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the committed snapshot publishes no site row for the
/// bound site.
const NO_SITE_ROW: &str = "The committed snapshot publishes no site row for the bound site.";

/// The honest line when the bound site's inventory holds no published row.
const NO_STOCK_ROWS: &str = "The committed period published no stock rows for the bound site.";

/// The honest line when the returned snapshot is not the observed one.
const SOURCE_CHANGED: &str =
    "The returned snapshot did not match the page's campaign, period, and foundation identity.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    match reader.snapshot(request.campaign, request.tick) {
        Ok(snapshot) if snapshot_identity_matches(&snapshot, request) => {
            inventory_outcome(bound_site_inventory(&snapshot, site))
        }
        Ok(_) => CardOutcome::Refused(SOURCE_CHANGED.to_owned()),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The returned snapshot must be the exact committed observation the page
/// shows: campaign, period, foundation digest and, when committed, the tick
/// identity.
#[must_use]
fn snapshot_identity_matches(snapshot: &ObserverEconomySnapshot, request: &CardRequest) -> bool {
    snapshot.campaign_id == request.campaign.as_uuid().to_string()
        && snapshot.resolve_tick == request.tick
        && crate::cli::identity_bytes(&snapshot.foundation_digest) == Some(request.foundation)
        && request.tick_hash.is_none_or(|hash| {
            snapshot
                .tick_content_hash
                .as_deref()
                .and_then(crate::cli::identity_bytes)
                == Some(hash)
        })
}

/// The bound site's published inventory rows, absent when the committed
/// snapshot publishes no site row for it.
///
/// The site identities are the snapshot's hex rows, decoded with the same
/// convention the page uses to bind a workplace to its site; an unparseable
/// identity never matches.
fn bound_site_inventory(
    snapshot: &ObserverEconomySnapshot,
    site: SiteId,
) -> Option<&[ProductionStock]> {
    let production = snapshot.production.as_ref()?;
    production
        .sites
        .iter()
        .find(|row| crate::cli::identity_bytes(&row.id) == Some(site.as_bytes()))
        .map(|row| row.inventory.as_slice())
}

/// What one bound site's published inventory reads as; an absent site row and
/// an empty inventory each name what is missing instead of inventing stock.
#[must_use]
fn inventory_outcome(inventory: Option<&[ProductionStock]>) -> CardOutcome {
    match inventory {
        Some(rows) if !rows.is_empty() => CardOutcome::Rows(compose(rows)),
        Some(_) => CardOutcome::Missing(NO_STOCK_ROWS.to_owned()),
        None => CardOutcome::Missing(NO_SITE_ROW.to_owned()),
    }
}

/// Pure composition: one row per returned stock row, in the returned order,
/// with every published field.
#[must_use]
pub(crate) fn compose(inventory: &[ProductionStock]) -> Vec<Vec<DossierSegment>> {
    inventory.iter().map(stock_row).collect()
}

/// One published stock row: the material label, its exact quantity and unit,
/// then the material identities the row carries.
fn stock_row(stock: &ProductionStock) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: format!("{}  ", stock.good),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: quantity_text(stock),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: format!(" | good {} | unit {}", stock.good_id, stock.unit_id),
            tone: DossierTone::Dim,
        },
    ]
}

/// The exact grouped quantity with its published unit; an empty unit adds no
/// separator and no trailing space.
fn quantity_text(stock: &ProductionStock) -> String {
    let quantity = human_numbers::grouped(u128::from(stock.quantity));
    if stock.unit.is_empty() {
        quantity
    } else {
        format!("{quantity} {}", stock.unit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn identity_hex(byte: u8) -> String {
        format!("{byte:02x}").repeat(32)
    }

    fn stock(
        good_byte: u8,
        unit_byte: u8,
        good: &str,
        unit: &str,
        quantity: u64,
    ) -> ProductionStock {
        ProductionStock {
            good_id: identity_hex(good_byte),
            unit_id: identity_hex(unit_byte),
            good: good.to_owned(),
            unit: unit.to_owned(),
            quantity,
        }
    }

    fn inventory() -> Vec<ProductionStock> {
        vec![
            stock(0x3f, 0x9a, "Flour", "kg", 1_200),
            stock(0x2b, 0x77, "Bottled water", "case", 0),
        ]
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
    fn stock_rows_keep_the_returned_order_with_every_published_field() {
        let rows = compose(&inventory());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            row_text(&rows[0]),
            format!(
                "Flour  1,200 kg | good {} | unit {}",
                identity_hex(0x3f),
                identity_hex(0x9a)
            )
        );
        assert_eq!(
            row_text(&rows[1]),
            format!(
                "Bottled water  0 case | good {} | unit {}",
                identity_hex(0x2b),
                identity_hex(0x77)
            )
        );
    }

    #[test]
    fn an_empty_inventory_is_a_named_missing_line_not_a_zero_stock() {
        let empty: &[ProductionStock] = &[];
        assert_eq!(
            inventory_outcome(Some(empty)),
            CardOutcome::Missing(
                "The committed period published no stock rows for the bound site.".to_owned()
            )
        );
        assert_eq!(
            inventory_outcome(None),
            CardOutcome::Missing(
                "The committed snapshot publishes no site row for the bound site.".to_owned()
            )
        );
    }

    #[test]
    fn an_empty_published_unit_adds_no_trailing_space() {
        let rows = compose(&[stock(0x3f, 0x9a, "Flour", "", 7)]);
        assert_eq!(
            row_text(&rows[0]),
            format!(
                "Flour  7 | good {} | unit {}",
                identity_hex(0x3f),
                identity_hex(0x9a)
            )
        );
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
