//! The reader capability, the committed-identity checks every card reads
//! through, and the reading of why work changed that three cards share. One
//! leaf module: cards import the module and call it qualified, so a card file
//! never imports a free function directly.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt::Display;

#[cfg(test)]
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::company_statements::{CompanyOpeningReport, CompanyStatementsError};
use babylon_persistence::money_journal::PublishedSitePeriod;
use babylon_persistence::observer_reader::{
    CountyClassGraph, FrameEvidence, ObserverEconomyError, ObserverEconomyReader,
    ObserverEconomySnapshot, ObserverMaterialCursor, ObserverVisibility, SavedReadings,
};
use babylon_persistence::production_observation::{self, WorkChangeLine, WorkChangeScope};
#[cfg(test)]
use babylon_persistence::production_observation::{NamedWorkplace, ProductionSnapshot};
use babylon_persistence::{CampaignNames, CausalEventError};
use babylon_practice_contract::{CausalEvent, EventCause, EventDecision, EventId};

use crate::class_graph::read::{ClassGraphReading, ClassGraphRefusal, PageObservation};
use crate::navigation::GodMode;
use crate::observer_map3d::money_map;
use crate::organizer::event_page::{self, PeriodRecord};
use crate::production;
use crate::ui::dossier_compose::{DossierSegment, DossierTone, Named};
use crate::wiki::card::{CardOutcome, CardRequest, ClassReading, OrganizerKnowledge};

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
    let report = opening_companies(request).ok()?;
    crate::wiki::workplace::select_owning_company(&report, site, request.foundation)
}

/// The companies as the campaign founded them, from what was saved beside the view where the page holds it: the reader
/// admits the whole founding to answer.
pub(crate) fn opening_companies(
    request: &CardRequest,
) -> Result<CompanyOpeningReport, CompanyStatementsError> {
    let saved = PAGE_READS.with_borrow(|page| {
        let readings = page.as_ref()?.saved(request)?;
        Some(readings.companies())
    });
    match saved.transpose()?.flatten() {
        Some(report) => Ok(report),
        None => economy_reader(request.visibility)?.company_opening_statements(request.campaign),
    }
}

/// The economy reader capability this page is showing; the two never mix. The cards of a page share one, because a
/// reader admits the campaign's whole foundation the first time it reads and keeps it.
pub(crate) fn economy_reader(
    visibility: ObserverVisibility,
) -> Result<ObserverEconomyReader, ObserverEconomyError> {
    let shared = PAGE_READS.with_borrow(|page| page.as_ref()?.reader.clone());
    if let Some(reader) = shared.filter(|reader| reader.visibility() == visibility) {
        return Ok(reader);
    }
    let reader = match visibility {
        ObserverVisibility::FullObserver => ObserverEconomyReader::from_observer_env(),
        ObserverVisibility::KnownPreview => ObserverEconomyReader::from_known_env(),
    }?;
    PAGE_READS.with_borrow_mut(|page| {
        if let Some(page) = page {
            page.reader.get_or_insert_with(|| reader.clone());
        }
    });
    Ok(reader)
}

/// One segment of a card's row.
pub(crate) fn segment(text: String, tone: DossierTone) -> DossierSegment {
    DossierSegment { text, tone }
}

/// The name of something that the player can pick from the page.
pub(crate) fn name(text: String, named: Named) -> DossierSegment {
    segment(text, DossierTone::Name(named))
}

/// Whose the other side of a payment is, by the journal's own key: a company's or a workplace's.
fn counterparty(key: &str) -> Option<Named> {
    let (kind, id) = key.split_once(':')?;
    let id = crate::cli::identity_bytes(id)?;
    match kind {
        "company" => Some(Named::Company(CompanyId::from_bytes(id))),
        "site_cash" => Some(Named::Workplace(SiteId::from_bytes(id))),
        _ => None,
    }
}

/// The name of the other side of a payment, which can be picked where it is a company or a workplace.
pub(crate) fn counterparty_name(key: Option<&str>, label: Option<&str>) -> DossierSegment {
    let words = counterparty_words(key, label);
    match key.and_then(counterparty) {
        Some(named) => name(words, named),
        None => segment(words, DossierTone::BoneDim),
    }
}

/// The honest line at the foundation, where no period has closed.
const NO_CLOSED_PERIOD: &str = "This reading begins with the first committed period.";

/// The honest line when the authenticated read carries no material frame this view may read.
const NO_MATERIAL_FRAME: &str = "This view holds no material frame for the committed period.";

thread_local! {
    /// What the page being composed on this thread has read of the country, and `None` while no page is. A page is
    /// composed on one thread, from its first card to its last.
    static PAGE_READS: RefCell<Option<PageReads>> = const { RefCell::new(None) };
}

/// What the cards of a page share: the reader, and the one reading of the country, which takes the whole country's
/// books. The client hands a page what its own reading of the period left, which spares the page that reading.
///
/// The reader stands beside the cursor because it owns the foundation the cursor points to: a cursor without its
/// reader answers nothing.
#[derive(Default)]
pub(crate) struct PageReads {
    pub(crate) reader: Option<ObserverEconomyReader>,
    /// The full view's evidence. The known-only view never holds it.
    pub(crate) cursor: Option<ObserverMaterialCursor>,
    /// What was saved from the period beside its view, where the client read that and not the period itself.
    pub(crate) saved: Option<SavedReadings>,
    pub(crate) snapshot: Option<ObserverEconomySnapshot>,
}

impl PageReads {
    /// Whether the page holds the committed snapshot of the request.
    fn holds_snapshot(&self, request: &CardRequest) -> bool {
        self.snapshot.as_ref().is_some_and(|read| {
            read.visibility == request.visibility && snapshot_drift(read, request).is_none()
        })
    }

    /// The saved readings of the request's period.
    fn saved(&self, request: &CardRequest) -> Option<&SavedReadings> {
        self.saved.as_ref().filter(|saved| {
            request.visibility == ObserverVisibility::FullObserver
                && request.tick_hash.is_some_and(|hash| {
                    saved.are_of(request.campaign, request.tick, request.foundation, hash)
                })
        })
    }

    /// The evidence of the request's period. The known-only view has none to read.
    fn source(&self, request: &CardRequest) -> Option<FrameEvidence<'_>> {
        self.saved(request).map(FrameEvidence::Saved).or_else(|| {
            self.cursor
                .as_ref()
                .filter(|cursor| {
                    request.visibility == ObserverVisibility::FullObserver
                        && cursor.completed_tick() == request.tick
                })
                .map(FrameEvidence::Cursor)
        })
    }

    /// Whether the page holds what a card reads evidence from.
    fn holds_evidence(&self, request: &CardRequest) -> bool {
        match request.visibility {
            ObserverVisibility::FullObserver => self.source(request).is_some(),
            ObserverVisibility::KnownPreview => self.holds_snapshot(request),
        }
    }
}

/// Ends a page's hold on what it read, also when a card panics: the thread goes on to other work.
struct PageEnds;

impl Drop for PageEnds {
    fn drop(&mut self) {
        PAGE_READS.set(None);
    }
}

/// Composes one page whose cards share one reading of the country, beginning with what the client holds of it.
pub(crate) fn over_one_reading<T>(held: PageReads, compose: impl FnOnce() -> T) -> T {
    let _ends = PageEnds;
    PAGE_READS.set(Some(held));
    compose()
}

/// Reads the country for the page being composed unless it `holds` what the card asks. The page keeps the committed
/// snapshot and, in the full view, the evidence that authenticates it for its next card.
fn read_country(
    request: &CardRequest,
    holds: fn(&PageReads, &CardRequest) -> bool,
) -> Result<(), ObserverEconomyError> {
    if PAGE_READS.with_borrow(|page| page.as_ref().is_some_and(|page| holds(page, request))) {
        return Ok(());
    }
    let reader = economy_reader(request.visibility)?;
    let full = request.visibility == ObserverVisibility::FullObserver;
    let mut cursor = PAGE_READS
        .with_borrow_mut(|page| page.as_mut()?.cursor.take())
        .filter(|_| full);
    let snapshot = reader.snapshot_with_cursor(request.campaign, request.tick, &mut cursor)?;
    PAGE_READS.with_borrow_mut(|page| {
        if let Some(page) = page {
            page.reader = Some(reader);
            page.cursor = cursor.filter(|_| full);
            page.snapshot = Some(snapshot);
        }
    });
    Ok(())
}

/// Composes a card from what the page holds once it holds what the card asks. A card composed alone is a page of one.
fn from_country<T>(
    request: &CardRequest,
    holds: fn(&PageReads, &CardRequest) -> bool,
    compose: impl FnOnce(&PageReads) -> T,
) -> Result<T, ObserverEconomyError> {
    if PAGE_READS.with_borrow(Option::is_none) {
        return over_one_reading(PageReads::default(), || {
            from_country(request, holds, compose)
        });
    }
    read_country(request, holds)?;
    PAGE_READS.with_borrow(|page| {
        page.as_ref()
            .map(compose)
            .ok_or(ObserverEconomyError::SourceChanged)
    })
}

/// Composes a card from the committed snapshot of the request, which all the cards of a page read once. Each card
/// checks its identity.
pub(crate) fn with_committed_snapshot(
    request: &CardRequest,
    compose: impl FnOnce(&ObserverEconomySnapshot) -> CardOutcome,
) -> CardOutcome {
    let composed = from_country(request, PageReads::holds_snapshot, |page| {
        page.snapshot.as_ref().map(compose)
    });
    match composed {
        Ok(Some(outcome)) => outcome,
        Ok(None) => CardOutcome::Refused(ObserverEconomyError::SourceChanged.to_string()),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// Read the page's committed frame through the material cursor that authenticates it. The snapshot read with the
/// cursor authenticates campaign, period, foundation and tick identity, and `read` checks them against the cursor
/// again; the snapshot is not content here.
pub(crate) fn with_material_cursor(
    request: &CardRequest,
    read: impl FnOnce(FrameEvidence<'_>, [u8; 32]) -> Result<CardOutcome, ObserverEconomyError>,
) -> CardOutcome {
    let Some(tick_hash) = request.tick_hash else {
        return CardOutcome::Missing(NO_CLOSED_PERIOD.to_owned());
    };
    let composed = from_country(request, PageReads::holds_evidence, |page| {
        page.source(request).map(|source| read(source, tick_hash))
    });
    match composed {
        Ok(Some(Ok(outcome))) => outcome,
        Ok(None) => CardOutcome::Missing(NO_MATERIAL_FRAME.to_owned()),
        Ok(Some(Err(error))) | Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The journal supplies either a company name or an account's place and trade.
/// Use the money map's wording for the latter (ADR412). Unassigned labor has no account.
pub(crate) fn counterparty_words(key: Option<&str>, label: Option<&str>) -> String {
    let (Some(key), Some(label)) = (key, label) else {
        return "Counterparty unnamed".to_owned();
    };
    if key.starts_with("company:") && key != label {
        return label.to_owned();
    }
    if let Some((place, trade)) = label.split_once('|') {
        return money_map::account_words(key, place, trade, None);
    }
    match label.split_once(':') {
        Some(("site_cash", _)) => "A workplace no company owns",
        Some(("household_cash", _)) => "A group of households",
        Some(("public_cash", _)) => "A government",
        Some(("organization_cash", _)) => "An organization",
        _ if key == label => "Counterparty unnamed",
        _ => label,
    }
    .to_owned()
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
    with_committed_snapshot(request, |snapshot| {
        work_change_outcome(snapshot, request, scope)
    })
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
            CardOutcome::Rows(work_change(&production_observation::work_change_lines(
                production, scope,
            )))
        },
    )
}

/// The reading's rows: a line about a workplace begins with its name, which leads there.
fn work_change(lines: &[WorkChangeLine]) -> Vec<Vec<DossierSegment>> {
    let words: Vec<String> = lines.iter().map(|line| line.words.clone()).collect();
    let mut rows = work_change_rows(&words);
    for (row, line) in rows.iter_mut().zip(lines) {
        if let Some(workplace) = &line.workplace {
            let site = crate::cli::identity_bytes(&workplace.id).map(SiteId::from_bytes);
            let tone = site.map_or(DossierTone::BoneDim, |site| {
                DossierTone::Name(Named::Workplace(site))
            });
            row.insert(
                0,
                DossierSegment {
                    text: production::business_name(&workplace.name),
                    tone,
                },
            );
        }
    }
    rows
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
        value_against_price: None,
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
const CLASS_NOT_GRANTED: &str = "Nothing grants the organization a reading of a class yet, so this page shows none of it in play. The full view shows the classes of the county.";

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

/// The text of a card row: the organizer's words separate with a middle dot, and a card row
/// separates with a pipe.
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
    /// The campaign's name for each id the events carry.
    pub(crate) names: CampaignNames,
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
    let reader = economy_reader(request.visibility).map_err(|error| refused(&error))?;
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
    let names = reader
        .campaign_names(request.campaign)
        .map_err(|error| refused(&error))?;
    Ok(PeriodEventsRead {
        period: committed.period,
        events: committed.events,
        decisions,
        names,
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
        names: &period.names,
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

/// The honest line of a class card at the founding.
const NO_CLASS_PERIOD: &str = "No period has closed yet, so the record holds no class reading.";

/// What the client's reading of the county's class hypergraph holds for the page of `request`
/// (ADR354); `None` while the client's read of that observation is in flight.
///
/// A known-only request and a request of another kind ask nothing, so a graph the full view
/// read never reaches a known-only page (UI-09). The founding stores no class reading, which
/// needs no read to say. Otherwise the answer is the client's one reading of the request's
/// own campaign, period, county, foundation and tick identity: the graph, or why there is
/// none.
#[must_use]
pub(crate) fn class_reading(
    request: &CardRequest,
    reading: Option<&ClassGraphReading>,
) -> Option<ClassReading> {
    if request.visibility != ObserverVisibility::FullObserver {
        return Some(ClassReading::NotAsked);
    }
    let Some((county, _)) = request.subject.class_parts() else {
        return Some(ClassReading::NotAsked);
    };
    let Ok(county) = CountyGeoid::try_from(county) else {
        return Some(ClassReading::Refused(
            "The page's subject names no county.".to_owned(),
        ));
    };
    let Some(tick_hash) = request.tick_hash.filter(|_| request.tick > 0) else {
        return Some(ClassReading::Missing(NO_CLASS_PERIOD.to_owned()));
    };
    let Some(reading) = reading else {
        return Some(ClassReading::Refused(
            "The classes of the county aren't drawn yet.".to_owned(),
        ));
    };
    let page = PageObservation {
        campaign: request.campaign,
        tick: request.tick,
        county,
        foundation: request.foundation,
        tick_hash,
    };
    Some(match reading.result_of(&page)? {
        Ok(graph) => ClassReading::Graph(Box::new(graph.clone())),
        Err(refusal) => unread_class(refusal),
    })
}

/// Why the client's read returned no graph, as a class card states it: missing where the
/// record stores no class reading for the observation, refused where the read failed.
fn unread_class(refusal: ClassGraphRefusal) -> ClassReading {
    match refusal {
        ClassGraphRefusal::NoPeriodClosed => ClassReading::Missing(NO_CLASS_PERIOD.to_owned()),
        ClassGraphRefusal::NotCaptured | ClassGraphRefusal::NotKept => {
            ClassReading::Missing(refusal.words())
        }
        ClassGraphRefusal::SourceChanged => {
            ClassReading::Refused(ObserverEconomyError::SourceChanged.to_string())
        }
        ClassGraphRefusal::Unavailable(error) => ClassReading::Refused(error.to_string()),
    }
}

/// The class hypergraph the request carries, or the card's outcome where it carries none. A
/// class card composes from this and reads nothing itself, so one reading serves every card
/// of the page.
pub(crate) fn class_graph(request: &CardRequest) -> Result<&CountyClassGraph, CardOutcome> {
    match &request.class_reading {
        ClassReading::Graph(graph) => Ok(graph.as_ref()),
        ClassReading::Missing(why) => Err(CardOutcome::Missing(why.clone())),
        ClassReading::Refused(why) => Err(CardOutcome::Refused(why.clone())),
        ClassReading::NotAsked => Err(CardOutcome::Refused(
            "The page's request carries no class reading.".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::class_graph::read::{self, ClassGraph, ClassGraphKey};
    use crate::classes::mapping::fixture;
    use crate::observer::{ObservationContext, Perspective};
    use crate::test_support::EnvVarGuard;
    use crate::turn_on_screen::TurnOnScreen;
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
            class_reading: ClassReading::NotAsked,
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
    fn an_account_no_company_owns_is_named_by_its_kind_and_never_by_its_code() {
        assert_eq!(
            counterparty_words(Some("company:1234"), Some("Food · National 1")),
            "Food · National 1"
        );
        assert_eq!(
            counterparty_words(Some("public_cash:0c9ae50b"), Some("public_cash:0c9ae50b")),
            "A government"
        );
        assert_eq!(
            counterparty_words(
                Some("household_cash:85e6cef4"),
                Some("household_cash:85e6cef4")
            ),
            "A group of households"
        );
        assert_eq!(
            counterparty_words(Some("site_cash:45879977"), Some("site_cash:45879977")),
            "A workplace no company owns"
        );
        assert_eq!(counterparty_words(None, None), "Counterparty unnamed");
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

    /// A line about a workplace begins with its name, and the name leads there.
    #[test]
    fn a_workplace_that_let_people_go_leads_there() {
        let lines = [
            WorkChangeLine::from("The workplaces that let the most go:".to_owned()),
            WorkChangeLine {
                workplace: Some(NamedWorkplace {
                    id: "ab".repeat(32),
                    name: "Detroit Bakery".to_owned(),
                }),
                words: ": 10 at work at the open, 9 at the close.".to_owned(),
            },
        ];
        let rows = work_change(&lines);
        assert_eq!(rows[0].len(), 1, "a heading names nobody");
        assert_eq!(
            rows[1],
            [
                name(
                    "Detroit Bakery".to_owned(),
                    Named::Workplace(SiteId::from_bytes([0xab; 32])),
                ),
                segment(
                    ": 10 at work at the open, 9 at the close.".to_owned(),
                    DossierTone::BoneDim,
                ),
            ]
        );
    }

    #[test]
    fn the_opening_line_and_each_listing_heading_stand_out() {
        let lines = [
            "10 at work at the open, 9 at the close (-10.0%): 1 let go.".to_owned(),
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

    // ---- The play check of 2026-12-16, third run: fault 17 ----

    /// The request of the page of the lumpen of Wayne County at the fixture observation.
    fn class_request(visibility: ObserverVisibility) -> CardRequest {
        CardRequest {
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Class, "26163-lumpen".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            visibility,
            workplace_site: None,
            ..request()
        }
    }

    /// The key of the client's reading of the observation `class_request` names.
    fn key_of_the_request() -> ClassGraphKey {
        ClassGraphKey {
            turn: TurnOnScreen {
                context: ObservationContext {
                    campaign: request().campaign,
                    perspective: Perspective::FullObserver,
                    tick: 3,
                    generation: 5,
                },
                foundation: "ab".repeat(32),
                tick_hash: Some("cd".repeat(32)),
            },
            county: read::wayne(),
            inside: BTreeSet::new(),
        }
    }

    fn full(graph: CountyClassGraph) -> ClassGraph {
        ClassGraph::Full(Box::new(graph))
    }

    #[test]
    fn a_class_page_takes_the_graph_the_client_holds_of_its_own_observation() {
        let held = ClassGraphReading::of(key_of_the_request(), Ok(full(fixture::wayne_graph())));
        assert_eq!(
            class_reading(
                &class_request(ObserverVisibility::FullObserver),
                Some(&held)
            ),
            Some(ClassReading::Graph(Box::new(fixture::wayne_graph())))
        );
    }

    /// One way a key can name another observation.
    type Change = fn(&mut ClassGraphKey);

    #[test]
    fn a_reading_of_another_observation_is_not_the_pages() {
        let changes: [(&str, Change); 7] = [
            ("campaign", |key| {
                key.turn.context.campaign = CampaignId::from_uuid(Uuid::from_u128(9));
            }),
            ("period", |key| key.turn.context.tick = 4),
            ("view", |key| {
                key.turn.context.perspective = Perspective::PlayerKnowledge;
            }),
            ("county", |key| {
                key.county = CountyGeoid::try_from("26125").expect("five ASCII digits");
            }),
            ("foundation", |key| key.turn.foundation = "ef".repeat(32)),
            ("tick identity", |key| {
                key.turn.tick_hash = Some("ef".repeat(32));
            }),
            ("no tick identity", |key| key.turn.tick_hash = None),
        ];
        for (what, change) in changes {
            let mut key = key_of_the_request();
            change(&mut key);
            let held = ClassGraphReading::of(key, Ok(full(fixture::wayne_graph())));
            assert_eq!(
                class_reading(
                    &class_request(ObserverVisibility::FullObserver),
                    Some(&held)
                ),
                None,
                "a reading of another {what} answers nothing of this page"
            );
        }
    }

    #[test]
    fn a_known_only_page_and_a_page_of_another_kind_never_take_the_graph() {
        // The client holds the full view's graph of the very same campaign and period.
        let held = ClassGraphReading::of(key_of_the_request(), Ok(full(fixture::wayne_graph())));
        assert_eq!(
            class_reading(
                &class_request(ObserverVisibility::KnownPreview),
                Some(&held)
            ),
            Some(ClassReading::NotAsked)
        );
        assert_eq!(
            class_reading(&request(), Some(&held)),
            Some(ClassReading::NotAsked)
        );
    }

    #[test]
    fn the_founding_and_each_refusal_of_the_read_are_named() {
        let founding = CardRequest {
            tick: 0,
            tick_hash: None,
            ..class_request(ObserverVisibility::FullObserver)
        };
        assert_eq!(
            class_reading(&founding, None),
            Some(ClassReading::Missing(NO_CLASS_PERIOD.to_owned()))
        );
        let request = class_request(ObserverVisibility::FullObserver);
        assert!(matches!(
            class_reading(&request, None),
            Some(ClassReading::Refused(_))
        ));
        for (refusal, expected) in [
            (
                ClassGraphRefusal::NotCaptured,
                ClassReading::Missing(ClassGraphRefusal::NotCaptured.words()),
            ),
            (
                ClassGraphRefusal::NotKept,
                ClassReading::Missing(ClassGraphRefusal::NotKept.words()),
            ),
            (
                ClassGraphRefusal::SourceChanged,
                ClassReading::Refused(ObserverEconomyError::SourceChanged.to_string()),
            ),
            (
                ClassGraphRefusal::Unavailable(ObserverEconomyError::Database),
                ClassReading::Refused(ObserverEconomyError::Database.to_string()),
            ),
        ] {
            let held = ClassGraphReading::of::<ClassGraph>(key_of_the_request(), Err(refusal));
            assert_eq!(class_reading(&request, Some(&held)), Some(expected));
        }
    }

    #[test]
    fn a_class_card_takes_what_the_request_carries_and_reads_nothing() {
        let mut request = class_request(ObserverVisibility::FullObserver);
        request.class_reading = ClassReading::Graph(Box::new(fixture::wayne_graph()));
        assert_eq!(class_graph(&request), Ok(&fixture::wayne_graph()));
        request.class_reading = ClassReading::Missing("no period stores one".to_owned());
        assert_eq!(
            class_graph(&request),
            Err(CardOutcome::Missing("no period stores one".to_owned()))
        );
        request.class_reading = ClassReading::NotAsked;
        assert!(matches!(
            class_graph(&request),
            Err(CardOutcome::Refused(_))
        ));
    }

    #[test]
    fn a_page_shares_its_reading_only_while_it_is_composed() {
        let composing = || PAGE_READS.with_borrow(Option::is_some);
        assert!(!composing());
        assert!(over_one_reading(PageReads::default(), composing));
        assert!(!composing());
    }
}
