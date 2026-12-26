//! A full observer's authenticated county rent series (ADR413). Fetch it on
//! demand, independently of the class plate's reading of the current graph.

use super::class_graph;
use super::class_graph::rent_history::{
    self, CountyRentCache, RentHistory, RentMarker, RentSample, RentScope,
};
use super::{ObserverEconomyError, ObserverEconomyReader};
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::observer_material;
use babylon_kernel::geography::CountyGeoid;
use postgres::Transaction;

const INVALID: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// All the markers in a single query, including the opening after it has aged out of the window.
fn markers(
    transaction: &mut Transaction<'_>,
    scope: RentScope,
    through: u64,
) -> Result<Vec<RentMarker>, ObserverEconomyError> {
    let wanted: Vec<i64> = rent_history::periods(through)
        .into_iter()
        .map(|period| i64::try_from(period).map_err(|_| ObserverEconomyError::TickAbsent))
        .collect::<Result<_, _>>()?;
    let rows = transaction
        .query(
            "SELECT resolve_tick, tick_content_hash, envelope_digest, envelope_layout_version \
         FROM public.v_committed_tick_status_v1 \
         WHERE campaign_id = $1 AND resolve_tick = ANY($2::bigint[]) ORDER BY resolve_tick",
            &[scope.campaign.as_uuid(), &wanted],
        )
        .map_err(|_| ObserverEconomyError::Database)?;
    if rows.len() != wanted.len() {
        return Err(ObserverEconomyError::TickAbsent);
    }
    rows.iter()
        .zip(wanted)
        .map(|(row, period)| {
            if row.try_get::<_, i64>(0).map_err(|_| INVALID)? != period
                || row.try_get::<_, i16>(3).map_err(|_| INVALID)? != 4
            {
                return Err(INVALID);
            }
            let digest = |column: usize| {
                row.try_get::<_, Vec<u8>>(column)
                    .ok()
                    .and_then(|bytes| bytes.try_into().ok())
                    .ok_or(INVALID)
            };
            Ok(RentMarker {
                scope,
                period: u64::try_from(period).map_err(|_| INVALID)?,
                tick_hash: digest(1)?,
                envelope: digest(2)?,
            })
        })
        .collect()
}

/// Extract only the three sums from the admitted graph of each missing close.
/// The complete material reader checks the envelope against the committed marker.
fn read_window(
    transaction: &mut Transaction<'_>,
    expected: &EconomicContentAdmission,
    missing: &[RentMarker],
) -> Result<Vec<RentSample>, ObserverEconomyError> {
    let first = missing.first().ok_or(INVALID)?;
    let last = missing.last().ok_or(INVALID)?;
    let mut samples = Vec::with_capacity(missing.len());
    observer_material::visit_graph_window(
        transaction,
        first.scope.campaign,
        expected,
        first.period,
        last.period,
        |stored| {
            let marker = *missing.get(samples.len()).ok_or(INVALID)?;
            let identity = stored.identity;
            if identity.resolve_tick() != marker.period
                || identity.foundation_digest() != marker.scope.foundation
                || identity.tick_content_hash().as_bytes() != &marker.tick_hash
            {
                return Err(ObserverEconomyError::SourceChanged);
            }
            let view = stored.graph.node_view();
            let hours = rent_history::county_hours(marker.scope.county, view.nodes, view.node_f64)?;
            samples.push(RentSample { marker, hours });
            Ok(())
        },
    )?;
    Ok(samples)
}

impl ObserverEconomyReader {
    /// The recorded award at the first close, this close's hours and the loss
    /// over years for one county in the full view. A campaign or county without
    /// class measurements has no reading. Reuse a cache between requests.
    ///
    /// # Errors
    /// Refuses restricted readers, the founding boundary, a stale frame,
    /// incomplete commitments and malformed or inconsistent stored evidence.
    pub fn county_rent_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: &str,
        tick_hash: &str,
        cache: &mut CountyRentCache,
    ) -> Result<Option<RentHistory>, ObserverEconomyError> {
        cache.begin(self.visibility(), tick)?;
        let (result, next) =
            self.with_statement_source(campaign, tick, |transaction, expected| {
                let (_, hash) = class_graph::authenticated_period(
                    transaction,
                    (campaign, tick, foundation, tick_hash),
                    expected,
                )?;
                if expected.initial_register().class_hours().is_none() {
                    return Ok(((None, CountyRentCache::default()), Some(hash)));
                }
                let scope = RentScope {
                    campaign,
                    county,
                    foundation: expected.digest(),
                };
                let wanted = markers(transaction, scope, tick)?;
                let through = *wanted.last().ok_or(INVALID)?;
                if through.tick_hash != hash {
                    return Err(ObserverEconomyError::SourceChanged);
                }
                let read = cache.refresh(through, &wanted, |missing| {
                    read_window(transaction, expected, missing)
                })?;
                Ok((read, Some(hash)))
            })?;
        *cache = next;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::{CountyRentCache, ObserverEconomyError, ObserverEconomyReader};
    use crate::identity::CampaignId;
    use crate::observer_reader::ObserverVisibility;
    use babylon_kernel::geography::CountyGeoid;
    use uuid::Uuid;

    #[test]
    fn the_known_only_reader_never_asks_for_an_observer_series_or_discloses_a_period() {
        let config = "host=127.0.0.1 port=1 user=unavailable dbname=unavailable"
            .parse()
            .expect("valid loopback configuration");
        let campaign = CampaignId::from_uuid(Uuid::from_u128(319));
        let county = CountyGeoid::try_from("26163").expect("Wayne");
        let mut cache = CountyRentCache::default();
        let reader = ObserverEconomyReader::connect(&config, ObserverVisibility::KnownPreview)
            .expect("a valid reader configuration");
        for tick in [0, 1, 52, u64::MAX] {
            assert_eq!(
                reader.county_rent_for_frame(
                    campaign, tick, county, "unknown", "unknown", &mut cache
                ),
                Err(ObserverEconomyError::Authority)
            );
        }
        let reader = ObserverEconomyReader::connect(&config, ObserverVisibility::FullObserver)
            .expect("a valid observer configuration");
        assert_eq!(
            reader.county_rent_for_frame(campaign, 0, county, "unknown", "unknown", &mut cache),
            Err(ObserverEconomyError::TickAbsent)
        );
    }
}
