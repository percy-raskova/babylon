//! The reader capability and the published-period identity check every card
//! reads through. One leaf module: cards import the module and call both
//! qualified, so a card file never imports a free function directly.

use babylon_material_circuit::CompanyId;
use babylon_persistence::money_journal::PublishedSitePeriod;
use babylon_persistence::observer_reader::{
    ObserverEconomyError, ObserverEconomyReader, ObserverVisibility,
};

use crate::wiki::card::CardRequest;

/// The bound site's owning company, resolved from the published opening
/// report's member rows. Any refusal — the capability absent, the report
/// refused, a foreign foundation, or membership that is unowned or
/// ambiguous — stays an unbound company; the page never guesses one.
pub(crate) fn owning_company_read(request: &CardRequest) -> Option<CompanyId> {
    let site = request.workplace_site?;
    let reader = economy_reader(request.visibility).ok()?;
    let report = reader.company_opening_statements(request.campaign).ok()?;
    crate::wiki::workplace::select_owning_company(&report, site, request.foundation)
}

/// The economy reader capability this page is showing; the two never mix.
pub(crate) fn economy_reader(
    visibility: ObserverVisibility,
) -> Result<ObserverEconomyReader, ObserverEconomyError> {
    match visibility {
        ObserverVisibility::FullObserver => ObserverEconomyReader::from_observer_env(),
        ObserverVisibility::KnownPreview => ObserverEconomyReader::from_known_env(),
    }
}

/// The published period must be the exact committed observation the page
/// shows: campaign, period, site, foundation and, when committed, the tick
/// identity.
#[must_use]
pub(crate) fn published_identity_matches(
    period: &PublishedSitePeriod,
    request: &CardRequest,
) -> bool {
    period.campaign_id == request.campaign
        && period.resolve_tick == request.tick
        && request.workplace_site == Some(period.site_id)
        && period.foundation_sha256 == request.foundation
        && request
            .tick_hash
            .is_none_or(|hash| period.tick_content_hash == hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use babylon_material_circuit::SiteId;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
    use uuid::Uuid;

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
        }
    }

    fn period(request: &CardRequest) -> PublishedSitePeriod {
        PublishedSitePeriod {
            campaign_id: request.campaign,
            site_id: SiteId::from_bytes([4; 32]),
            resolve_tick: request.tick,
            foundation_sha256: request.foundation,
            tick_content_hash: request.tick_hash.unwrap_or([0xcd; 32]),
            receipt_sha256: [0xee; 32],
            statement: None,
            stocks: Vec::new(),
        }
    }

    #[test]
    fn the_exact_committed_period_matches_and_drift_refuses() {
        let request = request();
        assert!(published_identity_matches(&period(&request), &request));

        let mut other_tick = period(&request);
        other_tick.resolve_tick += 1;
        assert!(!published_identity_matches(&other_tick, &request));

        let mut other_site = period(&request);
        other_site.site_id = SiteId::from_bytes([9; 32]);
        assert!(!published_identity_matches(&other_site, &request));

        let mut other_hash = period(&request);
        other_hash.tick_content_hash = [1; 32];
        assert!(!published_identity_matches(&other_hash, &request));
    }

    #[test]
    fn an_unbound_site_or_a_refused_reader_leaves_the_company_unbound() {
        // No bound site: the binding refuses before any reader is consulted.
        let mut unbound = request();
        unbound.workplace_site = None;
        assert_eq!(owning_company_read(&unbound), None);

        // A refused capability stays an unbound company, never a guess.
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        assert_eq!(owning_company_read(&request()), None);
    }
}
