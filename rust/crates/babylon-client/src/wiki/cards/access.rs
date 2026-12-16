//! The reader capability, the committed-identity checks every card reads
//! through, and the reading of why work changed that three cards share. One
//! leaf module: cards import the module and call it qualified, so a card file
//! never imports a free function directly.

use std::collections::BTreeSet;
use std::fmt::Display;

#[cfg(test)]
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::CompanyId;
use babylon_persistence::money_journal::PublishedSitePeriod;
use babylon_persistence::observer_reader::{
    CountyClassGraph, ObserverEconomyError, ObserverEconomyReader, ObserverEconomySnapshot,
    ObserverVisibility,
};
#[cfg(test)]
use babylon_persistence::production_observation::ProductionSnapshot;
use babylon_persistence::production_observation::{self, WorkChangeScope};
use babylon_persistence::CausalEventError;
use babylon_practice_contract::{CausalEvent, EventCause, EventDecision, EventId};

use crate::navigation::GodMode;
use crate::organizer::event_page::{self, PeriodRecord};
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardOutcome, CardRequest, OrganizerKnowledge};

/// The honest line when the committed observation is not the one requested.
const SNAPSHOT_DRIFT: &str = "The economic snapshot did not match the page's committed identity: ";

/// The honest line when the committed period publishes no production in this view.
const NO_PRODUCTION: &str = "The committed period publishes no production in this view.";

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

/// Name every snapshot identity field that drifted from the page request.
#[must_use]
pub(crate) fn snapshot_drift(
    snapshot: &ObserverEconomySnapshot,
    request: &CardRequest,
) -> Option<String> {
    let mut drifted: Vec<&str> = Vec::new();
    if snapshot.campaign_id != request.campaign.as_uuid().to_string() {
        drifted.push("campaign");
    }
    if snapshot.resolve_tick != request.tick {
        drifted.push("period");
    }
    if crate::cli::identity_bytes(&snapshot.foundation_digest) != Some(request.foundation) {
        drifted.push("foundation");
    }
    if snapshot
        .tick_content_hash
        .as_deref()
        .and_then(crate::cli::identity_bytes)
        != request.tick_hash
    {
        drifted.push("tick identity");
    }
    (!drifted.is_empty()).then(|| format!("{SNAPSHOT_DRIFT}{}.", drifted.join(", ")))
}

/// Why work changed at the committed period (ADR343, criterion 5), read for one scope: refused when the read
/// fails or is not the page's committed observation, missing when the period publishes no production.
pub(crate) fn work_change_read(request: &CardRequest, scope: WorkChangeScope<'_>) -> CardOutcome {
    let reader = match economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    match reader.snapshot(request.campaign, request.tick) {
        Ok(snapshot) => work_change_outcome(&snapshot, request, scope),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The reading of a snapshot already in hand.
#[must_use]
pub(crate) fn work_change_outcome(
    snapshot: &ObserverEconomySnapshot,
    request: &CardRequest,
    scope: WorkChangeScope<'_>,
) -> CardOutcome {
    if let Some(drift) = snapshot_drift(snapshot, request) {
        return CardOutcome::Refused(drift);
    }
    snapshot.production.as_ref().map_or_else(
        || CardOutcome::Missing(NO_PRODUCTION.to_owned()),
        |production| {
            CardOutcome::Rows(work_change_rows(
                &production_observation::work_change_lines(production, scope),
            ))
        },
    )
}

/// One row a line: the opening line and the listing's heading stand out.
#[must_use]
pub(crate) fn work_change_rows(lines: &[String]) -> Vec<Vec<DossierSegment>> {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let tone = if index == 0 {
                DossierTone::Bone
            } else if line.ends_with(':') {
                DossierTone::Gold
            } else {
                DossierTone::BoneDim
            };
            vec![DossierSegment {
                text: line.clone(),
                tone,
            }]
        })
        .collect()
}

/// A production projection with every row collection empty; tests replace only the collection they pin.
#[cfg(test)]
#[must_use]
pub(crate) fn empty_production() -> ProductionSnapshot {
    ProductionSnapshot {
        scenario_label: "michigan".to_owned(),
        duration: CampaignDuration::Continuous,
        content_authority_sha256: String::new(),
        physical_edges: Vec::new(),
        road_source: None,
        sites: Vec::new(),
        routes: Vec::new(),
        physical_routes: Vec::new(),
        freight: Vec::new(),
        freight_capacity_accounts: Vec::new(),
        freight_order_definitions: Vec::new(),
        events: Vec::new(),
        merchant_handling_accounts: Vec::new(),
        final_demand_accounts: Vec::new(),
        household_accounts: Vec::new(),
        household_service_accounts: Vec::new(),
        goods_price_accounts: Vec::new(),
        maintenance_account: None,
        labor_accounts: Vec::new(),
        staffing_accounts: Vec::new(),
        material_balance: None,
        observed_contexts: Vec::new(),
        national_observed_contexts: Vec::new(),
        process_attributions: Vec::new(),
        workplace_causes: Vec::new(),
        provenance: Vec::new(),
    }
}

/// The honest line when the client holds no organizer view of the page's period.
fn no_view(tick: u64) -> String {
    format!(
        "The client holds no organizer view of committed period {tick}, so this page cannot show what the organization knows of it."
    )
}

/// The missing read of a card that composes from the organizer view, when the request carries
/// no facts of the subject (ADR354): the client holds no view of the period, or the view does
/// not hold the subject, which `not_held` says in the card's own words.
#[must_use]
pub(crate) fn known_gap(known: &OrganizerKnowledge, tick: u64, not_held: &str) -> CardOutcome {
    match known {
        OrganizerKnowledge::NoView => CardOutcome::Missing(no_view(tick)),
        OrganizerKnowledge::NotAsked
        | OrganizerKnowledge::SubjectNotHeld
        | OrganizerKnowledge::Agency(_)
        | OrganizerKnowledge::Stoppage(_) => CardOutcome::Missing(not_held.to_owned()),
    }
}

/// The refusal of a full-view-only card in the known-only view, in the card's own words, which
/// name the full view; `None` in the full view. A card asks this before it opens a reader, so
/// the known-only view reads nothing of the full view (UI-09).
#[must_use]
pub(crate) fn full_view_only(request: &CardRequest, known_only: &str) -> Option<CardOutcome> {
    match request.visibility {
        ObserverVisibility::KnownPreview => Some(CardOutcome::Refused(known_only.to_owned())),
        ObserverVisibility::FullObserver => None,
    }
}

/// The honest line of a class card in the known-only view.
const CLASS_NOT_GRANTED: &str = "Nothing grants the organization a reading of a class yet, so this page shows none of it in play. The full view reads the county's class hypergraph.";

/// The missing read of a class card in the known-only view; `None` in the full view. A class
/// card asks this before it opens a reader.
#[must_use]
pub(crate) fn class_not_granted(request: &CardRequest) -> Option<CardOutcome> {
    match request.visibility {
        ObserverVisibility::KnownPreview => {
            Some(CardOutcome::Missing(CLASS_NOT_GRANTED.to_owned()))
        }
        ObserverVisibility::FullObserver => None,
    }
}

/// The text of a row in the card font, which carries no middle dot: the organizer's words
/// separate with one, and a card row separates with a pipe.
#[must_use]
pub(crate) fn exact_font(text: &str) -> String {
    text.replace('\u{b7}', "|")
}

/// One committed period's events and the decision bodies read for their causes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PeriodEventsRead {
    /// The period the events closed in.
    pub(crate) period: u64,
    /// The events in append order.
    pub(crate) events: Vec<CausalEvent>,
    /// The body of each decision a cause names, where a period stored one.
    pub(crate) decisions: Vec<EventDecision>,
}

/// The committed events of the page's period through the full observer's reader, bound to the
/// page's committed observation. The error is the card's outcome: missing at the founding,
/// refused when the read fails or is of another observation.
pub(crate) fn period_events_read(request: &CardRequest) -> Result<PeriodEventsRead, CardOutcome> {
    if request.visibility != ObserverVisibility::FullObserver {
        return Err(CardOutcome::Refused(
            "The committed events are a full-view reading.".to_owned(),
        ));
    }
    if request.tick == 0 {
        return Err(CardOutcome::Missing(
            "No period has closed yet, so the record holds no event.".to_owned(),
        ));
    }
    let refused = |error: &dyn Display| CardOutcome::Refused(error.to_string());
    let reader = ObserverEconomyReader::from_observer_env().map_err(|error| refused(&error))?;
    let committed = reader
        .committed_period_events(request.campaign, request.tick)
        .map_err(|error| refused(&error))?;
    if committed.campaign_id != request.campaign
        || committed.period != request.tick
        || request.tick_hash != Some(committed.tick_content_hash)
    {
        return Err(CardOutcome::Refused(
            "The committed events did not match the page's committed identity.".to_owned(),
        ));
    }
    let digests: BTreeSet<[u8; 32]> = committed
        .events
        .iter()
        .flat_map(|event| &event.causes)
        .filter_map(|cause| match cause {
            EventCause::Decision(digest) => Some(*digest),
            EventCause::Event(_) => None,
        })
        .collect();
    let mut decisions = Vec::with_capacity(digests.len());
    for digest in digests {
        match reader.committed_event_decision(request.campaign, digest) {
            Ok(stored) => decisions.push(stored.decision),
            // The row names a body that no period stored as not read.
            Err(CausalEventError::DecisionAbsent) => {}
            Err(error) => return Err(refused(&error)),
        }
    }
    Ok(PeriodEventsRead {
        period: committed.period,
        events: committed.events,
        decisions,
    })
}

/// Which events of `events` are `own`, or came after one: an event that names a chosen event
/// as its cause is chosen too, to any depth. One answer for each event, in order.
fn with_what_came_after(events: &[CausalEvent], own: impl Fn(&CausalEvent) -> bool) -> Vec<bool> {
    let ids: Vec<EventId> = events.iter().map(CausalEvent::event_id).collect();
    let mut chosen: Vec<bool> = events.iter().map(own).collect();
    loop {
        let follows: Vec<usize> = events
            .iter()
            .enumerate()
            .filter(|(index, event)| {
                !chosen[*index]
                    && event.causes.iter().any(|cause| {
                        matches!(cause, EventCause::Event(id)
                            if ids.iter().zip(&chosen).any(|(known, picked)| *picked && known == id))
                    })
            })
            .map(|(index, _)| index)
            .collect();
        if follows.is_empty() {
            return chosen;
        }
        for index in follows {
            chosen[index] = true;
        }
    }
}

/// The rows of the events of `period` that are `own` or came after one, in record order, in
/// the words of the events page outside god mode (ADR340 E16): who did what after what and
/// what it cost, and never a decision's body. The first line of an event stands out.
#[must_use]
pub(crate) fn event_rows(
    period: &PeriodEventsRead,
    own: impl Fn(&CausalEvent) -> bool,
) -> Vec<Vec<DossierSegment>> {
    let record = PeriodRecord {
        period: period.period,
        events: &period.events,
        decisions: &period.decisions,
    };
    let chosen = with_what_came_after(&period.events, own);
    let mut rows = Vec::new();
    for (event, _) in period
        .events
        .iter()
        .zip(chosen)
        .filter(|(_, chosen)| *chosen)
    {
        let Some(detail) = event_page::event_detail(&record, event.ordinal, GodMode::Off) else {
            continue;
        };
        for (index, line) in detail.lines().enumerate() {
            rows.push(vec![DossierSegment {
                text: exact_font(line),
                tone: if index == 0 {
                    DossierTone::Bone
                } else {
                    DossierTone::BoneDim
                },
            }]);
        }
    }
    rows
}

/// The class hypergraph of the page's county through the full observer's reader, bound to the
/// page's committed observation. The error is the card's outcome: missing where no period
/// stores a class reading, refused when the read fails.
pub(crate) fn class_graph_read(request: &CardRequest) -> Result<CountyClassGraph, CardOutcome> {
    let refused = |why: &str| CardOutcome::Refused(why.to_owned());
    if request.visibility != ObserverVisibility::FullObserver {
        return Err(refused("The class hypergraph is a full-view reading."));
    }
    let (county, _) = request
        .subject
        .class_parts()
        .ok_or_else(|| refused("The page's subject is not a class identity."))?;
    let county = CountyGeoid::try_from(county)
        .map_err(|_| refused("The page's subject names no county."))?;
    let Some(tick_hash) = request.tick_hash.filter(|_| request.tick > 0) else {
        return Err(CardOutcome::Missing(
            "No period has closed yet, so the record holds no class reading.".to_owned(),
        ));
    };
    let reader = ObserverEconomyReader::from_observer_env()
        .map_err(|error| CardOutcome::Refused(error.to_string()))?;
    reader
        .county_class_graph_for_frame(
            request.campaign,
            request.tick,
            county,
            &crate::dossier::hex_bytes(request.foundation),
            &crate::dossier::hex_bytes(tick_hash),
        )
        .map_err(|error| match error {
            ObserverEconomyError::ClassHypergraphNotCaptured => CardOutcome::Missing(
                "This campaign has no class hypergraph: its opening seeded none, so no period stores one.".to_owned(),
            ),
            ObserverEconomyError::ClassHypergraphPeriodNotKept => CardOutcome::Missing(
                "The class reading is kept for the last two periods only; this period is older.".to_owned(),
            ),
            other => CardOutcome::Refused(other.to_string()),
        })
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
            known: OrganizerKnowledge::NotAsked,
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

    fn snapshot(request: &CardRequest) -> ObserverEconomySnapshot {
        ObserverEconomySnapshot {
            campaign_id: request.campaign.as_uuid().to_string(),
            resolve_tick: request.tick,
            foundation_digest: crate::dossier::hex_bytes(request.foundation),
            nominal_world_hash: None,
            tick_content_hash: request.tick_hash.map(crate::dossier::hex_bytes),
            envelope_digest: None,
            visibility: request.visibility,
            counties: Vec::new(),
            production: None,
        }
    }

    #[test]
    fn the_work_change_reading_refuses_drift_and_names_a_period_without_production() {
        let request = request();
        let mut drifted = snapshot(&request);
        drifted.resolve_tick += 1;
        assert_eq!(
            work_change_outcome(&drifted, &request, WorkChangeScope::Country),
            CardOutcome::Refused(
                "The economic snapshot did not match the page's committed identity: period."
                    .to_owned()
            )
        );
        assert_eq!(
            work_change_outcome(&snapshot(&request), &request, WorkChangeScope::Country),
            CardOutcome::Missing(NO_PRODUCTION.to_owned())
        );
        let mut empty = snapshot(&request);
        empty.production = Some(empty_production());
        let CardOutcome::Rows(rows) =
            work_change_outcome(&empty, &request, WorkChangeScope::County("26163"))
        else {
            panic!("a period with production reads as rows");
        };
        assert_eq!(rows.len(), 1);
        assert!(rows[0][0]
            .text
            .starts_with("No committed staffing in this view"));
    }

    #[test]
    fn the_opening_line_and_each_listing_heading_stand_out() {
        let lines = [
            "10 at work at the open, 9 at the close (-10.0%); hired 0, let go 1.".to_owned(),
            "The workplaces that let the most go:".to_owned(),
            "  Detroit Bakery (bakery, county 26163): -1; could not pay".to_owned(),
        ];
        let tones: Vec<DossierTone> = work_change_rows(&lines)
            .iter()
            .map(|row| row[0].tone)
            .collect();
        assert_eq!(
            tones,
            [DossierTone::Bone, DossierTone::Gold, DossierTone::BoneDim]
        );
    }
}
