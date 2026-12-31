//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{
    CityPdEncounter, OrganizerAidPending, OrganizerAidResolution, OrganizerMaterialAidPreview,
};
use crate::national_economy::NationalGamePolicy;

use super::{
    collection_preview, material_preview, AbroadPage, CompanyThere, ContradictionsPage,
    HoldingPage, LandPage, MeetingDone, NationsPage, OrganizationLocal, OrganizerCollectionPreview,
    PaidStriker, PeopleThere, PrisonsPage, StruckWorkplace, WorkplaceWalkout,
};

use babylon_practice_contract::{
    CountyPayments, CountyReviewProjection, OrganizerCommand, OrganizerCommitment,
    OrganizerPreview, OrganizerStrikeCall, OrganizerView,
};

use postgres::{GenericClient, IsolationLevel};

use serde::{Deserialize, Serialize};

use crate::identity::CampaignId;
use crate::material_runtime::{
    DurableMaterialRuntime, MaterialRuntimeError, MaterialRuntimeFoundation,
};
use crate::runtime_session::RuntimeSessionErrorCode;
use crate::ArchiveEvidenceClass;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::{FinalDemandPrincipalId, MaterialCircuitState};
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_practice_contract::OrganizerCollectionResolution;
use babylon_practice_contract::OrganizerConfig;
use babylon_practice_contract::OrganizerPeriodJournal;
use babylon_practice_contract::{
    EngagementCard, EngagementFaction, EngagementResult, EngagementStateSide, FactionTarget,
    OrganizerChoice,
};
use babylon_tick::material_world::{EngagementOffer, MaterialTickReceipts};
use babylon_tick::roster_graph;
use postgres::Row;
use std::collections::BTreeSet;

use super::county_debt;
use super::strike_fund::ClosedFundReceipts;
use crate::national_economy::government::CountyGovernmentPage;

/// The portion of the controlled body's incidence authorized for this view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerBodyPart {
    /// Handle valid only within this reconstructed graph session.
    pub runtime_hyperedge_id: u64,
    /// Stable structural key's scenario component.
    pub scenario: String,
    /// Stable structural key's local-name component.
    pub local_name: String,
    /// Sorted intersection of actual incidence with the actor's disclosed positions.
    pub contributors: Vec<u64>,
    /// Attribution of the authored incidence.
    pub evidence_class: ArchiveEvidenceClass,
}

/// A missing authenticated read is distinct from an affirmative absence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrganizerBodyDisclosure {
    /// No authenticated, attributed projection is available.
    Unavailable,
    /// An authenticated graph establishes absence for this actor.
    KnownAbsent,
    /// Only the allowed incidence is disclosed.
    Partial(OrganizerBodyPart),
}

/// The authenticated material source behind a body disclosure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrganizerBodySource {
    /// The attributed graph belongs to the admitted opening foundation.
    Foundation {
        /// Exact authenticated material foundation digest.
        foundation_digest: [u8; 32],
    },
    /// The attributed graph belongs to an authenticated committed tail.
    Committed {
        /// Exact durable tick identity.
        tick_content_hash: [u8; 32],
        /// Nominal material world identity recorded by that tick.
        world_hash: [u8; 32],
    },
}

/// Campaign, actor and period to which this disclosure belongs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerBodyScope {
    /// Campaign owning the source.
    pub campaign_id: [u8; 16],
    /// Controlled actor for this disclosure.
    pub actor_id: u64,
    /// Committed period represented by this disclosure.
    pub period: u64,
    /// Captured organizer content identity.
    pub content_digest: [u8; 32],
    /// Authenticated source, absent when no source is available.
    pub source: Option<OrganizerBodySource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerSnapshot {
    pub view: OrganizerView,
    pub body: OrganizerBodyDisclosure,
    pub body_scope: OrganizerBodyScope,
    pub city_pd_encounters: Vec<CityPdEncounter>,
    pub pending: Option<OrganizerCommitment>,
    /// The captured duration: a finite campaign's final period is its verdict period.
    pub duration: CampaignDuration,
    /// The player chose to keep playing past the final period (ADR370). Absent on the wire
    /// while false, so a snapshot of a campaign still within its duration keeps its bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continued: bool,
    pub aid: Vec<OrganizerMaterialAidPreview>,
    pub pending_aid: Vec<OrganizerAidPending>,
    pub aid_resolutions: Vec<OrganizerAidResolution>,
    #[serde(deserialize_with = "collection_preview::required_nullable")]
    pub collection: Option<OrganizerCollectionPreview>,
    pub collection_resolutions: Vec<OrganizerCollectionResolution>,
    /// How each fight the organization's kept receipts name ended (Contact). Absent on the wire where there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fights: Vec<OrganizerFight>,
    /// The county review as the player sees it. Absent for a campaign with no county review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_review: Option<CountyReviewProjection>,
    /// The county's government as the organization knows it (ADR364, design G.3). Absent for a
    /// campaign whose game holds no county government.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub government: Option<CountyGovernmentPage>,
    /// What the country gets from each region abroad, and what the loss of one does at home (ADR392). Absent for
    /// a world whose graph holds no region, and on a disclosure made from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abroad: Option<AbroadPage>,
    /// The farmland of the country and of the regions abroad, and what its last harvest took from it (ADR440).
    /// Absent for a world whose farms stand on none, and on a disclosure made from a register alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<LandPage>,
    /// The jails and prisons, and where each uprising stands (ADR450). Absent for a world that holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prisons: Option<PrisonsPage>,
    /// Who holds the organization's county, by three counts (ADR521). Absent for a campaign with no county of its
    /// own, and on a disclosure made from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holding: Option<HoldingPage>,
    /// The organization's own contradictions as the game measured them at the last close (ADR422). Absent on a
    /// disclosure made from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contradictions: Option<ContradictionsPage>,
    /// The locals the organization holds, in the order of their workplaces (ADR423). Empty on a disclosure made
    /// from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locals: Vec<OrganizationLocal>,
    /// The partners that stand in one coalition with the organization, by their ids, in ascending order (ADR423).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allies: Vec<u64>,
    /// Employment and transfer coverage at our workplace and each measured county target (ADR425).
    /// Includes workplaces with zero workers. Absent on the wire before the first close, for a world
    /// without the class layer, and on a disclosure made from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people_there: Vec<PeopleThere>,
    /// Whose the workplaces are that the organization knows from the inside (ADR570 S8). Empty in a world without
    /// companies, and on a disclosure made from a register alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companies_there: Vec<CompanyThere>,
    /// The most recent walkout for each workplace we can call at, from the same close.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walkouts: Vec<WorkplaceWalkout>,
    /// What our standing strike asks for in a year at each workplace it stands at, and what stoppages there have cost the
    /// employer, as the rule weighs them. Absent while no call stands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standing_asks: Vec<StruckWorkplace>,
    /// What the organization's meeting of the period that closed did. Absent before the first close, and for a
    /// campaign that keeps no organization book.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_done: Option<MeetingDone>,
    /// The members our strike fund paid within the year. Empty on the wire where it paid nobody.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paid_strikers: Vec<PaidStriker>,
    /// Who lives in the county by nation, and what the settler program took and paid (ADR480). Absent for a world
    /// that counts no nation, and on a disclosure made from a register alone, which has no graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nations: Option<NationsPage>,
    /// The engagement the next period would deal at the organization's workplace (Contact).
    /// Absent where the campaign has no agitation terms, and on a disclosure made from a register
    /// alone, which has no replay identity to key the dice with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engagement: Option<OrganizerEngagementOffer>,
}

/// How one fight ended (Contact), from the period's journal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerFight {
    pub period: u64,
    /// The H3 cell index of the hex it was fought at.
    pub site: u64,
    pub result: EngagementResult,
    /// Whether the militia was on the other side, and not the State (ADR481).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub militia: bool,
    /// Whether we went to it (ADR507).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sought: bool,
}

/// What an engagement at one site would be dealt in the next period (Contact): the movement's
/// deck the player loads a hand from, the State's side of the county, and the dice key, so the
/// table can play the duel out before the command is sealed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerEngagementOffer {
    pub period: u64,
    pub site: u64,
    pub deck: Vec<EngagementCard>,
    pub deck_digest: [u8; 32],
    pub state: EngagementStateSide,
    /// The militia, where we can go to it instead of to the State (ADR507).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sought: Option<EngagementFaction>,
    pub key: [u8; 32],
}

impl From<EngagementOffer> for OrganizerEngagementOffer {
    fn from(offer: EngagementOffer) -> Self {
        Self {
            period: offer.period,
            site: offer.site,
            deck: offer.deck,
            deck_digest: offer.deck_digest,
            state: offer.state,
            sought: offer.sought,
            key: offer.key,
        }
    }
}

fn disclose_partner_counties(
    view: &mut OrganizerView,
    config: &OrganizerConfig,
    state: &MaterialCircuitState,
) {
    for partner in &mut view.aid_partners {
        let Some(binding) = config.aid_bindings.iter().find(|binding| {
            binding.partner.actor_id == partner.actor_id && binding.kind == partner.kind
        }) else {
            continue;
        };
        let id = FinalDemandPrincipalId::from_bytes(binding.recipient_principal_id);
        partner.location = state
            .final_demand_principals
            .binary_search_by_key(&id, |principal| principal.id)
            .ok()
            .map(|index| state.final_demand_principals[index].location)
            .filter(|location| matches!(location, EconomicLocation::County(_)));
    }
}

/// Put what the organization's own households are paid at its workplace on the notice of the call (PF3, PF10).
fn disclose_strike_pay(
    view: &mut OrganizerView,
    config: &OrganizerConfig,
    register: &babylon_tick::material_world::MaterialWorldRegister,
) {
    if let (Some(notice), Some(organizer)) = (&mut view.strike, register.organizer_state()) {
        notice.pay = super::strike_pay::disclosed(config, organizer, register.state());
    }
}

/// Put the fund's cash and the orders on it for the period that opens on the notice of the call (PF3).
fn disclose_strike_fund(
    view: &mut OrganizerView,
    config: &OrganizerConfig,
    register: &babylon_tick::material_world::MaterialWorldRegister,
) {
    let Some(notice) = &mut view.strike else {
        return;
    };
    if let Some(flows) = super::strike_fund::disclosed(
        config,
        register.organizer_state(),
        register.state(),
        register.pay_fight(),
    ) {
        notice.fund.get_or_insert_default().flows = Some(flows);
    }
}

/// Put on the view what only the world's register knows: the public venue, the partners' counties, the pay
/// and the fund behind the call, and the nodes of the State's tree City PD has used on the organization.
fn disclose_register_facts(
    view: &mut OrganizerView,
    config: &OrganizerConfig,
    register: &babylon_tick::material_world::MaterialWorldRegister,
) {
    view.public_workplace_contact = register.public_venue().is_some();
    disclose_partner_counties(view, config, register.state());
    disclose_strike_pay(view, config, register);
    disclose_strike_fund(view, config, register);
    super::state_nodes::disclose(view, config, register);
}

fn county_payments(snapshot: &OrganizerSnapshot) -> Option<CountyPayments> {
    snapshot.county_review.as_ref()?.debt.as_ref()?.payments
}

fn disclose_totals(snapshot: &mut OrganizerSnapshot, payments: Option<CountyPayments>) {
    let payments = payments.filter(|p| p.period == snapshot.view.period);
    if let Some(debt) = snapshot
        .county_review
        .as_mut()
        .and_then(|review| review.debt.as_mut())
    {
        debt.payments = payments;
    }
}

fn disclose_payments(snapshot: &mut OrganizerSnapshot, closed: Option<&ClosedFundReceipts>) {
    let payments = closed.and_then(|close| close.county);
    disclose_totals(snapshot, payments);
    if let Some(page) = &mut snapshot.government {
        let spending = closed.and_then(|close| close.spending.as_ref());
        county_debt::disclose_page(page, payments, spending);
    }
}

/// Bind received aid disclosures to the exact authenticated material register.
pub(crate) fn aid_snapshot_matches(
    catalog: &MaterialCatalog,
    register: &babylon_tick::material_world::MaterialWorldRegister,
    snapshot: &OrganizerSnapshot,
) -> Result<bool, RuntimeSessionErrorCode> {
    let config = register
        .organizer_config()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let state = register
        .organizer_state()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let journal = register
        .organizer_journal()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let mut expected_view = babylon_practice_contract::organizer_view(
        config,
        state,
        journal,
        config.controlled_actor_id,
    )
    .map_err(|_| RuntimeSessionErrorCode::OrganizerRefused)?;
    disclose_register_facts(&mut expected_view, config, register);
    // The register keeps no receipt of a closed period: `closed_fund_answers` answers for those figures
    // and for the forecast read from them.
    super::strike_fund::carry_closed(&mut expected_view.strike, snapshot.view.strike.as_ref());
    super::strike_fund::carry_forecast(&mut expected_view, &snapshot.view);
    super::strike_fund::carry_pay_cuts(&mut expected_view, &snapshot.view);
    let encounters_match = encounter_snapshot_matches(register, snapshot)?;
    let mut county = super::county_review::projection(catalog, register, journal)?;
    if let Some(debt) = county.as_mut().and_then(|review| review.debt.as_mut()) {
        debt.payments = county_payments(snapshot).filter(|p| p.period == register.completed_tick());
    }
    Ok(encounters_match
        && expected_view == snapshot.view
        && material_preview::projections(catalog, register.state(), config, state.period)?
            == snapshot.aid
        && state
            .pending_aid
            .iter()
            .map(material_preview::pending)
            .collect::<Vec<_>>()
            == snapshot.pending_aid
        && aid_history(journal, &expected_view) == snapshot.aid_resolutions
        && fight_history(journal, &expected_view) == snapshot.fights
        && super::meeting_done::read(journal, expected_view.period) == snapshot.meeting_done
        && super::paid_strikers::read(state) == snapshot.paid_strikers
        && super::contradictions::standing_asks(register, standing_calls(&expected_view))?
            == snapshot.standing_asks
        && county == snapshot.county_review)
}

/// The calls of the standing strike that `view` tells of, the first one first (ADR506).
fn standing_calls(view: &OrganizerView) -> impl Iterator<Item = OrganizerStrikeCall> + '_ {
    let first = view.strike.and_then(|notice| notice.call);
    first.into_iter().chain(view.strike_spread.iter().copied())
}

/// Whether what the snapshot says the strike fund took and paid in the period that closed is what that
/// period's committed receipts hold (PER-403), its forecast of a call the one they give (ADR349 R7), and its cuts of
/// pay theirs. The county ledger must match the same close's payments.
pub(crate) fn closed_fund_answers(
    register: &babylon_tick::material_world::MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
    snapshot: &OrganizerSnapshot,
) -> Result<bool, RuntimeSessionErrorCode> {
    let config = register
        .organizer_config()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    if receipts.resolve_tick != snapshot.view.period {
        return Ok(false);
    }
    let closed = ClosedFundReceipts::of_register(register, receipts)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let payments = closed.county;
    let held = snapshot
        .government
        .as_ref()
        .and_then(|page| page.ledger.get().ok());
    Ok(payments == county_payments(snapshot)
        && held.is_none_or(|ledger| {
            ledger.spending == closed.spending
                && ledger.debt.as_ref().and_then(|debt| debt.payments) == payments
        })
        && super::strike_fund::closed_answers(
            config,
            register.pay_fight(),
            register.organizer_state().zip(register.organizer_journal()),
            &closed,
            snapshot.view.strike.as_ref(),
        )
        && super::strike_fund::forecast_answers(register, &closed, &snapshot.view)
        && super::strike_fund::pay_cuts_answer(register, &closed, &snapshot.view))
}

/// Put on a disclosure made from `register` what the strike fund took and paid in the period that closed,
/// and what the county paid, from that period's committed `receipts`.
///
/// # Errors
/// Refuses an inconsistent county close.
pub(crate) fn disclose_closed_fund(
    snapshot: &mut OrganizerSnapshot,
    register: &babylon_tick::material_world::MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
) -> Result<(), RuntimeSessionErrorCode> {
    let closed = ClosedFundReceipts::of_register(register, receipts)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    disclose_payments(snapshot, Some(&closed));
    if let Some(config) = register.organizer_config() {
        super::strike_fund::disclose_closed(
            &mut snapshot.view.strike,
            config,
            register.pay_fight(),
            register.organizer_state().zip(register.organizer_journal()),
            snapshot.view.period,
            Some(&closed),
        );
    }
    super::strike_fund::disclose_forecast(&mut snapshot.view, register, Some(&closed));
    Ok(())
}

/// Carry onto a disclosure made from a register alone the closed period's fund figures `shown` holds: the
/// register keeps no receipt of a closed period and cannot refuse them. Figures the disclosure read from
/// receipts stay its own.
pub(crate) fn carry_closed_fund(snapshot: &mut OrganizerSnapshot, shown: &OrganizerSnapshot) {
    super::strike_fund::carry_closed(&mut snapshot.view.strike, shown.view.strike.as_ref());
    super::strike_fund::carry_forecast(&mut snapshot.view, &shown.view);
    super::strike_fund::carry_pay_cuts(&mut snapshot.view, &shown.view);
    if county_payments(snapshot).is_none() {
        disclose_totals(snapshot, county_payments(shown));
    }
}

/// Audit a response against an already authenticated register. Live admission
/// separately validates the captured PostgreSQL projection before serialization.
pub(crate) fn encounter_snapshot_matches(
    register: &babylon_tick::material_world::MaterialWorldRegister,
    snapshot: &OrganizerSnapshot,
) -> Result<bool, RuntimeSessionErrorCode> {
    Ok(super::encounter::projections(register)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?
        == snapshot.city_pd_encounters)
}

pub(crate) fn captured_organizer_snapshot(
    catalog: &MaterialCatalog,
    register: &babylon_tick::material_world::MaterialWorldRegister,
    pending: Option<OrganizerCommitment>,
    duration: CampaignDuration,
) -> Result<OrganizerSnapshot, RuntimeSessionErrorCode> {
    let config = register
        .organizer_config()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let state = register
        .organizer_state()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let journal = register
        .organizer_journal()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let mut view = babylon_practice_contract::organizer_view(
        config,
        state,
        journal,
        config.controlled_actor_id,
    )
    .map_err(|_| RuntimeSessionErrorCode::OrganizerRefused)?;
    disclose_register_facts(&mut view, config, register);
    Ok(OrganizerSnapshot {
        body: OrganizerBodyDisclosure::Unavailable,
        body_scope: OrganizerBodyScope {
            campaign_id: config.campaign_id,
            actor_id: view.actor_id,
            period: view.period,
            content_digest: view.content_digest,
            source: None,
        },
        city_pd_encounters: super::encounter::projections(register)
            .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?,
        aid: material_preview::projections(catalog, register.state(), config, state.period)?,
        pending_aid: state
            .pending_aid
            .iter()
            .map(material_preview::pending)
            .collect(),
        aid_resolutions: aid_history(journal, &view),
        collection: collection_preview::projection(register.state(), config, state.period)?,
        collection_resolutions: collection_history(journal, &view),
        fights: fight_history(journal, &view),
        county_review: super::county_review::projection(catalog, register, journal)?,
        government: None,
        abroad: None,
        land: None,
        prisons: None,
        holding: None,
        contradictions: None,
        locals: Vec::new(),
        allies: Vec::new(),
        people_there: Vec::new(),
        companies_there: Vec::new(),
        walkouts: Vec::new(),
        standing_asks: super::contradictions::standing_asks(register, standing_calls(&view))?,
        meeting_done: super::meeting_done::read(journal, view.period),
        paid_strikers: super::paid_strikers::read(state),
        nations: None,
        engagement: None,
        view,
        pending,
        duration,
        continued: false,
    })
}

/// Opening-only attribution retained privately across runtime reconstruction.
pub(crate) struct OrganizerBodyAttribution {
    actor: StableElementKey,
    body: Option<StableElementKey>,
    members: BTreeSet<StableElementKey>,
}

fn body_attribution_from_graph(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    actor_id: u64,
) -> Option<OrganizerBodyAttribution> {
    if resolver.scenario_scope() != crate::national_economy::NATIONAL_SCENARIO_ID {
        return None;
    }
    let actor = resolver
        .node_handle_by_local_name(roster_graph::COLLECTIVE)
        .ok()?;
    let actor_key = resolver.node_key(actor).ok()?.clone();
    let bodies = graph.hyperedges_of(actor, "ORGANIZATION_BODY").ok()?;
    let (body, members) = match bodies.as_slice() {
        [] => (None, BTreeSet::new()),
        [body] => {
            let key = resolver.hyperedge_key(*body).ok()?.clone();
            if !matches!(&key, StableElementKey::Hyperedge { local_name, .. } if *local_name == format!("organizer-participant-body-{actor_id}"))
            {
                return None;
            }
            let mut members = BTreeSet::new();
            for member in graph.members_of(*body).ok()? {
                members.insert(resolver.node_key(member).ok()?.clone());
            }
            (Some(key), members)
        }
        _ => return None,
    };
    Some(OrganizerBodyAttribution {
        actor: actor_key,
        body,
        members,
    })
}

/// Capture only the authenticated Designed national opening's body provenance.
pub(crate) fn opening_body_attribution(
    foundation: &MaterialRuntimeFoundation,
) -> Option<OrganizerBodyAttribution> {
    use crate::economic_catalog::SourceArtifactKind;
    let catalog = foundation
        .graph_foundation
        .content_bundle()
        .economic_catalog()?;
    let config = catalog.organizer_config()?;
    if foundation.register.organizer_config() != Some(config) {
        return None;
    }
    let policy = NationalGamePolicy::from_captured_bytes(
        catalog.source(SourceArtifactKind::NationalGamePolicy)?,
    )
    .ok()?;
    if policy.organizer.evidence_class != "Designed" {
        return None;
    }
    body_attribution_from_graph(
        foundation.graph.graph(),
        foundation.graph.stable_resolver(),
        config.controlled_actor_id,
    )
}

fn project_body(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    view: &OrganizerView,
    attribution: Option<&OrganizerBodyAttribution>,
) -> Result<OrganizerBodyDisclosure, RuntimeSessionErrorCode> {
    let Some(attribution) = attribution else {
        return Ok(OrganizerBodyDisclosure::Unavailable);
    };
    let Ok(actor) = resolver.node_handle_by_local_name(roster_graph::COLLECTIVE) else {
        return Ok(OrganizerBodyDisclosure::Unavailable);
    };
    let bodies = graph
        .hyperedges_of(actor, "ORGANIZATION_BODY")
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    if resolver.node_key(actor).ok() != Some(&attribution.actor) {
        return Ok(OrganizerBodyDisclosure::Unavailable);
    }
    if bodies.is_empty() {
        return Ok(if attribution.body.is_none() {
            OrganizerBodyDisclosure::KnownAbsent
        } else {
            OrganizerBodyDisclosure::Unavailable
        });
    }
    let [body] = bodies.as_slice() else {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    };
    let StableElementKey::Hyperedge {
        scenario,
        local_name,
    } = resolver
        .hyperedge_key(*body)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?
    else {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    };
    if resolver.hyperedge_key(*body).ok() != attribution.body.as_ref() {
        return Ok(OrganizerBodyDisclosure::Unavailable);
    }
    if *local_name != format!("organizer-participant-body-{}", view.actor_id) {
        return Err(RuntimeSessionErrorCode::StorageRefused);
    }
    let members = graph
        .members_of(*body)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    let mut contributors = Vec::new();
    for position in &view.positions {
        let name = format!("organizer-contributor-{}", position.contributor_id);
        let Ok(node) = resolver.node_handle_by_local_name(&name) else {
            continue;
        };
        if !members.contains(&node) {
            continue;
        }
        if resolver
            .node_key(node)
            .ok()
            .is_none_or(|key| !attribution.members.contains(key))
        {
            return Ok(OrganizerBodyDisclosure::Unavailable);
        }
        contributors.push(position.contributor_id);
    }
    contributors.sort_unstable();
    contributors.dedup();
    Ok(OrganizerBodyDisclosure::Partial(OrganizerBodyPart {
        runtime_hyperedge_id: body.0,
        scenario: scenario.clone(),
        local_name: local_name.clone(),
        contributors,
        evidence_class: ArchiveEvidenceClass::Designed,
    }))
}

fn aid_history(
    journal: &OrganizerPeriodJournal,
    view: &OrganizerView,
) -> Vec<super::material_preview::OrganizerAidResolution> {
    let retained: BTreeSet<_> = view
        .receipts
        .iter()
        .filter(|r| r.actor_id == view.actor_id && r.period <= view.period)
        .map(|r| r.receipt_id)
        .collect();
    let original: BTreeSet<_> = journal
        .periods
        .iter()
        .flat_map(|p| &p.aid_receipts)
        .filter(|r| retained.contains(&r.practice.receipt_id))
        .map(|r| r.authorization.gift.commitment.commitment_id)
        .collect();
    journal
        .periods
        .iter()
        .filter(|p| p.period <= view.period)
        .flat_map(material_preview::resolutions)
        .filter(|r| {
            r.practice.actor_id == view.actor_id
                && original.contains(&r.pending.original_commitment_id)
                && (retained.contains(&r.practice.receipt_id)
                    || r.practice.period == r.pending.dispatch_period
                    || r.pending
                        .response
                        .as_ref()
                        .is_some_and(|response| response.receipt_id == r.practice.receipt_id))
        })
        .collect()
}

// Collection amounts and outcomes follow the actor's retained practice
// receipts, joined to their original command and period.
pub(crate) fn collection_history(
    journal: &OrganizerPeriodJournal,
    view: &OrganizerView,
) -> Vec<OrganizerCollectionResolution> {
    journal
        .periods
        .iter()
        .flat_map(|entries| &entries.collection_receipts)
        .filter(|row| {
            row.practice.actor_id == view.actor_id
                && row.fact.period <= view.period
                && view.receipts.iter().any(|receipt| {
                    receipt.actor_id == view.actor_id
                        && receipt.receipt_id == row.practice.receipt_id
                        && receipt.period == row.practice.period
                        && receipt.period == row.fact.period
                        && receipt.commitment_id == Some(row.fact.original_commitment_id)
                })
        })
        .cloned()
        .collect()
}

/// The fights the actor's kept receipts name, each with how it ended.
pub(crate) fn fight_history(
    journal: &OrganizerPeriodJournal,
    view: &OrganizerView,
) -> Vec<OrganizerFight> {
    journal
        .periods
        .iter()
        .filter_map(|entries| entries.engagement.as_ref())
        .filter(|record| {
            record.period <= view.period
                && view.receipts.iter().any(|receipt| {
                    receipt.actor_id == view.actor_id
                        && receipt.period == record.period
                        && matches!(receipt.choice, OrganizerChoice::Engage(_))
                })
        })
        .filter_map(|record| {
            Some(OrganizerFight {
                period: record.period,
                site: record.site,
                result: record.result()?.clone(),
                militia: record.faction.is_some(),
                sought: record.faction == Some(FactionTarget::Sought),
            })
        })
        .collect()
}

pub(crate) fn decode_commitment(bytes: &[u8]) -> Result<OrganizerCommitment, MaterialRuntimeError> {
    if bytes.len() > 8192 {
        return Err(MaterialRuntimeError::Bounds);
    }
    let value: OrganizerCommitment =
        serde_json::from_slice(bytes).map_err(|_| MaterialRuntimeError::OrganizerStorage)?;
    if serde_json::to_vec(&value).map_err(|_| MaterialRuntimeError::OrganizerStorage)? != bytes {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    babylon_practice_contract::validate_organizer_commitment(&value)
        .map_err(|_| MaterialRuntimeError::OrganizerStorage)?;
    Ok(value)
}

pub(crate) fn stored_commitment(
    row: &Row,
    campaign: CampaignId,
) -> Result<OrganizerCommitment, MaterialRuntimeError> {
    let value = decode_commitment(&row.get::<_, Vec<u8>>("commitment_bytes"))?;
    let command =
        serde_json::to_vec(&value.command).map_err(|_| MaterialRuntimeError::OrganizerStorage)?;
    if value.command.campaign_id != *campaign.canonical_bytes()
        || row.get::<_, Vec<u8>>("command_bytes") != command
        || row.get::<_, Vec<u8>>("nonce") != value.command.nonce
        || u64::try_from(row.get::<_, i64>("resolves_period")).ok() != Some(value.resolves_period)
        || row.get::<_, Vec<u8>>("commitment_sha256") != value.commitment_id
    {
        return Err(MaterialRuntimeError::OrganizerStorage);
    }
    Ok(value)
}

pub(crate) fn pending(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    period: u64,
) -> Result<Option<OrganizerCommitment>, MaterialRuntimeError> {
    capture_pending(client, campaign, period)?
        .admit()
        .map(|value| value.map(|(commitment, _)| commitment))
}

/// Commitment and consumption are read together from the exact mutable command row.
pub(crate) struct CapturedOrganizerCommand {
    campaign: CampaignId,
    row: Option<Row>,
}

pub(crate) fn capture_pending(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    period: u64,
) -> Result<CapturedOrganizerCommand, MaterialRuntimeError> {
    let period = i64::try_from(period).map_err(|_| MaterialRuntimeError::Bounds)?;
    let row = client.query_opt("SELECT commitment_bytes,command_bytes,nonce,resolves_period,commitment_sha256,consumed_period FROM babylon_state.organizer_command_v1 WHERE campaign_id=$1 AND resolves_period=$2", &[campaign.as_uuid(), &period])?;
    Ok(CapturedOrganizerCommand { campaign, row })
}

impl CapturedOrganizerCommand {
    pub(crate) fn admit(
        self,
    ) -> Result<Option<(OrganizerCommitment, Option<i64>)>, MaterialRuntimeError> {
        self.row
            .map(|row| {
                let commitment = stored_commitment(&row, self.campaign)?;
                let consumed = row.try_get("consumed_period")?;
                Ok((commitment, consumed))
            })
            .transpose()
    }
}

pub(crate) fn classify(error: &MaterialRuntimeError) -> RuntimeSessionErrorCode {
    match error {
        MaterialRuntimeError::DatabaseLockRefused(_) => RuntimeSessionErrorCode::StorageBusy,
        MaterialRuntimeError::DatabaseStatementCanceled(_) => {
            RuntimeSessionErrorCode::StorageCanceled
        }
        MaterialRuntimeError::TailConflict => RuntimeSessionErrorCode::StaleExpectedTail,
        _ => RuntimeSessionErrorCode::StorageRefused,
    }
}

impl DurableMaterialRuntime {
    /// Reconstruct the sole current next-period batch from durable accepted inputs.
    /// # Errors
    /// Refuses stale storage or a malformed captured practice contract.
    pub fn next_action_batch(&self) -> Result<OrderedPracticeActionBatch, MaterialRuntimeError> {
        let session = self.session().graph_session().session_identity().clone();
        let register = self.session().material();
        let next = self
            .session()
            .completed_tick()
            .checked_add(1)
            .ok_or(MaterialRuntimeError::Bounds)?;
        if let (Some(config), Some(state)) =
            (register.organizer_config(), register.organizer_state())
        {
            let mut client = self.organizer_connection()?;
            self.require_organizer_tail(&mut client)?;
            let commitment = pending(&mut client, self.campaign_id(), next)?;
            return babylon_practice_contract::organizer_action_batch(
                config,
                state,
                commitment.as_ref(),
                session,
            )
            .map_err(|_| MaterialRuntimeError::OrganizerStorage);
        }
        OrderedPracticeActionBatch::empty(session, next).map_err(|_| MaterialRuntimeError::Bounds)
    }

    /// Whether captured campaign content enables the bounded organizer loop.
    #[must_use]
    pub fn has_organizer(&self) -> bool {
        self.session().material().organizer_config().is_some()
    }
    /// Disclose to `snapshot` the strike fund as the period closed and as it is forecast, the cuts of pay
    /// in the county at that close, and the county's government as the organization knows it.
    fn disclose_fund_and_government(
        &self,
        snapshot: &mut OrganizerSnapshot,
    ) -> Result<(), RuntimeSessionErrorCode> {
        let register = self.session().material();
        if let Some(config) = register.organizer_config() {
            super::strike_fund::disclose_closed(
                &mut snapshot.view.strike,
                config,
                register.pay_fight(),
                register.organizer_state().zip(register.organizer_journal()),
                snapshot.view.period,
                self.closed_fund.as_ref(),
            );
        }
        super::strike_fund::disclose_forecast(
            &mut snapshot.view,
            register,
            self.closed_fund.as_ref(),
        );
        super::strike_fund::disclose_pay_cuts(
            &mut snapshot.view,
            register,
            self.closed_fund.as_ref(),
            self.lookup.pay(),
        );
        super::disclose_government(
            snapshot,
            self.session().catalog(),
            register,
            self.session().county_government(),
        )?;
        disclose_payments(snapshot, self.closed_fund.as_ref());
        Ok(())
    }

    /// Read the holdings at the same close as the strike fund shown in the view.
    fn disclose_holding(
        &self,
        snapshot: &mut OrganizerSnapshot,
    ) -> Result<(), RuntimeSessionErrorCode> {
        let period = snapshot.view.period;
        snapshot.holding = super::holding::read(
            self.session().material(),
            self.session().graph_session().graph(),
            period,
            self.closed_fund
                .as_ref()
                .and_then(|closed| closed.holding(period)),
            snapshot
                .view
                .strike
                .as_ref()
                .and_then(|strike| strike.fund.as_ref()?.closed.as_ref())
                .map_or(0, |fund| fund.dues_micros),
        )?;
        Ok(())
    }

    /// Read the county, the organization's ties and the people it can reach from this same close.
    fn disclose_graph_readings(
        &self,
        snapshot: &mut OrganizerSnapshot,
    ) -> Result<(), RuntimeSessionErrorCode> {
        let graph_session = self.session().graph_session();
        snapshot.land = super::land::read(graph_session.graph(), snapshot.view.period)?;
        snapshot.prisons = super::prisons::read(graph_session.graph(), snapshot.view.period)?;
        snapshot.nations = super::nations::read(
            graph_session.graph(),
            graph_session.stable_resolver(),
            snapshot.view.period,
        )?;
        self.disclose_holding(snapshot)?;
        snapshot.contradictions = Some(super::contradictions::read(
            self.session(),
            self.closed_fund.as_ref(),
        )?);
        snapshot.locals = super::locals::read(self.session())?;
        snapshot.walkouts = super::walkouts::read(self.session(), &snapshot.view)?;
        snapshot.allies = super::locals::allies(self.session())?;
        snapshot.people_there = super::people_there::read(self.session())?;
        snapshot.companies_there =
            super::companies_there::read(self.session().material(), &snapshot.view);
        Ok(())
    }

    /// Read the controlled organization and its durable pending ruling.
    /// # Errors
    /// Refuses unavailable authority, stale storage or malformed accepted inputs.
    pub fn organizer_snapshot(&self) -> Result<OrganizerSnapshot, RuntimeSessionErrorCode> {
        let register = self.session().material();
        let state = register
            .organizer_state()
            .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
        let mut client = self
            .organizer_connection()
            .map_err(|error| classify(&error))?;
        let mut tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        self.require_organizer_tail(&mut tx)
            .map_err(|error| classify(&error))?;
        let pending = pending(
            &mut tx,
            self.campaign_id(),
            state
                .period
                .checked_add(1)
                .ok_or(RuntimeSessionErrorCode::CommitRefused)?,
        )
        .map_err(|error| classify(&error))?;
        let tick =
            i64::try_from(state.period).map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
        let future: bool = tx.query_one("SELECT EXISTS (SELECT 1 FROM babylon_state.organizer_encounter_v1 WHERE campaign_id=$1 AND resolve_tick>$2) OR EXISTS (SELECT 1 FROM babylon_meta.archive_knowledge_grant_v1 WHERE campaign_id=$1 AND grant_key LIKE 'city-pd-%' AND granted_tick>$2)", &[self.campaign_id().as_uuid(), &tick])
            .map_err(MaterialRuntimeError::from).map_err(|error| classify(&error))?.get(0);
        if future {
            return Err(RuntimeSessionErrorCode::StorageRefused);
        }
        crate::organizer_archive::capture_projection(&mut tx, self.campaign_id(), state.period)
            .and_then(|projection| projection.validate(register))
            .map_err(|error| classify(&error))?;
        tx.commit()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        let mut snapshot = captured_organizer_snapshot(
            self.session().catalog(),
            register,
            pending,
            self.session().duration(),
        )?;
        snapshot.continued = self.session().continued();
        if snapshot.body_scope.campaign_id != *self.campaign_id().canonical_bytes()
            || snapshot.view.period != self.session().completed_tick()
        {
            return Err(RuntimeSessionErrorCode::StorageRefused);
        }
        self.disclose_fund_and_government(&mut snapshot)?;
        let source = match self.tail() {
            None if snapshot.view.period == 0 => OrganizerBodySource::Foundation {
                foundation_digest: self.session().foundation_digest(),
            },
            Some(tail) if tail.resolve_tick() == snapshot.view.period => {
                OrganizerBodySource::Committed {
                    tick_content_hash: *tail.tick_content_hash().as_bytes(),
                    world_hash: tail.result_world_hash(),
                }
            }
            _ => return Err(RuntimeSessionErrorCode::StorageRefused),
        };
        let graph_session = self.session().graph_session();
        snapshot.body = project_body(
            graph_session.graph(),
            graph_session.stable_resolver(),
            &snapshot.view,
            self.body_attribution.as_ref(),
        )?;
        snapshot.body_scope.source = Some(source);
        snapshot.abroad = super::abroad::read(graph_session.graph(), snapshot.view.period)?;
        self.disclose_graph_readings(&mut snapshot)?;
        if let Some(terms) = register
            .organizer_config()
            .and_then(|config| config.agitation)
        {
            snapshot.engagement = self
                .session()
                .engagement_offer(terms.workplace_cell)
                .map_err(|_| RuntimeSessionErrorCode::OrganizerRefused)?
                .map(OrganizerEngagementOffer::from);
        }
        Ok(snapshot)
    }
    /// Preview a ruling from the current actor-safe knowledge and commitments.
    /// # Errors
    /// Refuses stale, unsupported or completed campaign scopes.
    pub fn preview_organizer_command(
        &self,
        command: &OrganizerCommand,
    ) -> Result<OrganizerPreview, RuntimeSessionErrorCode> {
        let register = self.session().material();
        let config = register
            .organizer_config()
            .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
        let state = register
            .organizer_state()
            .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
        if command.campaign_id != *self.campaign_id().canonical_bytes() {
            return Err(RuntimeSessionErrorCode::OrganizerRefused);
        }
        material_preview::validate_selected(
            self.session().catalog(),
            register.state(),
            config,
            state.period,
            command,
        )?;
        let mut client = self
            .organizer_connection()
            .map_err(|error| classify(&error))?;
        self.require_organizer_tail(&mut client)
            .map_err(|error| classify(&error))?;
        if !self.session().horizon().can_advance(state.period) {
            return Err(RuntimeSessionErrorCode::HorizonComplete);
        }
        let mut preview = babylon_practice_contract::preview_organizer(config, state, command)
            .map_err(|_| RuntimeSessionErrorCode::OrganizerRefused)?;
        preview.review = super::county_review::review_preview(register, command)?;
        Ok(preview)
    }
    /// Durably admit one immutable ruling without advancing the campaign.
    /// # Errors
    /// Refuses invalid authority, stale scope, conflicting nonce reuse or storage failure.
    pub fn submit_organizer_command(
        &self,
        command: &OrganizerCommand,
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        let register = self.session().material();
        let config = register
            .organizer_config()
            .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
        let state = register
            .organizer_state()
            .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
        if command.campaign_id != *self.campaign_id().canonical_bytes()
            || command.actor_id != config.controlled_actor_id
            || command.authority_id != config.input_authority_id
        {
            return Err(RuntimeSessionErrorCode::OrganizerRefused);
        }
        material_preview::validate_selected(
            self.session().catalog(),
            register.state(),
            config,
            state.period,
            command,
        )?;
        let command_bytes =
            serde_json::to_vec(command).map_err(|_| RuntimeSessionErrorCode::InvalidRequest)?;
        let mut client = self
            .organizer_connection()
            .map_err(|error| classify(&error))?;
        let mut tx = client
            .transaction()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        tx.batch_execute("SET LOCAL search_path TO pg_catalog; SET LOCAL synchronous_commit TO on")
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        // Serialize commands against each other and advances while allowing financial foreign keys.
        tx.query_one(
            "SELECT campaign_id FROM babylon_state.material_campaign_foundation_v3
             WHERE campaign_id=$1 FOR NO KEY UPDATE",
            &[self.campaign_id().as_uuid()],
        )
        .map_err(MaterialRuntimeError::from)
        .map_err(|error| classify(&error))?;
        if let Some(row) = tx.query_opt("SELECT commitment_bytes,command_bytes,nonce,resolves_period,commitment_sha256 FROM babylon_state.organizer_command_v1 WHERE campaign_id=$1 AND nonce=$2", &[self.campaign_id().as_uuid(), &&command.nonce[..]]).map_err(MaterialRuntimeError::from).map_err(|error| classify(&error))? {
            if row.get::<_,Vec<u8>>("command_bytes") != command_bytes { return Err(RuntimeSessionErrorCode::OrganizerNonceConflict); }
            return stored_commitment(&row, self.campaign_id()).map_err(|error| classify(&error));
        }
        self.require_organizer_tail(&mut tx)
            .map_err(|error| classify(&error))?;
        if !self.session().horizon().can_advance(state.period) {
            return Err(RuntimeSessionErrorCode::HorizonComplete);
        }
        let accepted = babylon_practice_contract::admit_organizer(config, state, command)
            .map_err(|_| RuntimeSessionErrorCode::OrganizerRefused)?;
        if pending(&mut tx, self.campaign_id(), accepted.resolves_period)
            .map_err(|error| classify(&error))?
            .is_some()
        {
            return Err(RuntimeSessionErrorCode::OrganizerAlreadyCommitted);
        }
        let bytes =
            serde_json::to_vec(&accepted).map_err(|_| RuntimeSessionErrorCode::InvalidRequest)?;
        let period = i64::try_from(accepted.resolves_period)
            .map_err(|_| RuntimeSessionErrorCode::InvalidRequest)?;
        tx.execute("INSERT INTO babylon_state.organizer_command_v1 (campaign_id,nonce,resolves_period,command_bytes,commitment_bytes,commitment_sha256) VALUES ($1,$2,$3,$4,$5,$6)", &[self.campaign_id().as_uuid(),&&command.nonce[..],&period,&command_bytes,&bytes,&&accepted.commitment_id[..]]).map_err(MaterialRuntimeError::from).map_err(|error| classify(&error))?;
        tx.commit()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        Ok(accepted)
    }
    /// Withdraw the accepted ruling `commitment_id` that waits for the next period, so that
    /// another may be submitted in its place.
    ///
    /// A ruling joins committed history only when its period commits and consumes it; until then
    /// its row carries no reference to a committed period, so deleting it rewrites no history.
    /// The deletion holds the campaign's lock, as submission and the advance do, so it happens
    /// wholly before or wholly after an advance, and an advance prepared on the withdrawn ruling
    /// refuses at its commit.
    ///
    /// # Errors
    /// Refuses with [`RuntimeSessionErrorCode::OrganizerNotPending`] when no unconsumed ruling
    /// named `commitment_id` waits for the next period, and on a stale tail or storage failure.
    pub fn withdraw_organizer_command(
        &self,
        commitment_id: &[u8; 32],
    ) -> Result<OrganizerCommitment, RuntimeSessionErrorCode> {
        if self.session().material().organizer_config().is_none() {
            return Err(RuntimeSessionErrorCode::OrganizerUnavailable);
        }
        let next = self
            .session()
            .completed_tick()
            .checked_add(1)
            .ok_or(RuntimeSessionErrorCode::InvalidRequest)?;
        let period = i64::try_from(next).map_err(|_| RuntimeSessionErrorCode::InvalidRequest)?;
        let mut client = self
            .organizer_connection()
            .map_err(|error| classify(&error))?;
        let mut tx = client
            .transaction()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        tx.batch_execute("SET LOCAL search_path TO pg_catalog; SET LOCAL synchronous_commit TO on")
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        tx.query_one(
            "SELECT campaign_id FROM babylon_state.material_campaign_foundation_v3
             WHERE campaign_id=$1 FOR NO KEY UPDATE",
            &[self.campaign_id().as_uuid()],
        )
        .map_err(MaterialRuntimeError::from)
        .map_err(|error| classify(&error))?;
        self.require_organizer_tail(&mut tx)
            .map_err(|error| classify(&error))?;
        let Some((pending, None)) = capture_pending(&mut tx, self.campaign_id(), next)
            .and_then(CapturedOrganizerCommand::admit)
            .map_err(|error| classify(&error))?
        else {
            return Err(RuntimeSessionErrorCode::OrganizerNotPending);
        };
        if pending.commitment_id != *commitment_id {
            return Err(RuntimeSessionErrorCode::OrganizerNotPending);
        }
        let deleted = tx
            .execute(
                "DELETE FROM babylon_state.organizer_command_v1
                 WHERE campaign_id=$1 AND nonce=$2 AND resolves_period=$3 AND consumed_period IS NULL",
                &[
                    self.campaign_id().as_uuid(),
                    &&pending.command.nonce[..],
                    &period,
                ],
            )
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        if deleted != 1 {
            return Err(RuntimeSessionErrorCode::StorageRefused);
        }
        tx.commit()
            .map_err(MaterialRuntimeError::from)
            .map_err(|error| classify(&error))?;
        Ok(pending)
    }
    fn require_organizer_tail(
        &self,
        client: &mut impl GenericClient,
    ) -> Result<(), MaterialRuntimeError> {
        let row = client.query_one("SELECT count(*),coalesce(max(resolve_tick),0),coalesce(bool_and(envelope_layout_version=4),true) FROM babylon_state.tick_commit WHERE campaign_id=$1", &[self.campaign_id().as_uuid()])?;
        let count: i64 = row.try_get(0)?;
        let tick: i64 = row.try_get(1)?;
        let versions: bool = row.try_get(2)?;
        if count != tick
            || !versions
            || u64::try_from(tick).ok() != Some(self.session().completed_tick())
        {
            return Err(MaterialRuntimeError::TailConflict);
        }
        let marker = if tick == 0 {
            None
        } else {
            client.query_opt("SELECT tick_content_hash,envelope_digest FROM babylon_state.tick_commit WHERE campaign_id=$1 AND resolve_tick=$2", &[self.campaign_id().as_uuid(), &tick])?
        };
        match (self.tail(), self.tail_envelope_digest(), marker) {
            (None, None, None) if tick == 0 => Ok(()),
            (Some(expected), Some(digest), Some(row))
                if u64::try_from(tick).ok() == Some(expected.resolve_tick())
                    && row.try_get::<_, Vec<u8>>(0)? == expected.tick_content_hash().as_bytes()
                    && row.try_get::<_, Vec<u8>>(1)? == digest =>
            {
                Ok(())
            }
            _ => Err(MaterialRuntimeError::TailConflict),
        }
    }
}

#[cfg(test)]
mod collection_history_tests {
    use super::*;
    use crate::organizer_aid_fixture as fixture;
    use babylon_bsl::structural_verbs::CollectingSink;
    use babylon_graph::memory::MemoryGraph;
    use babylon_material_circuit::{
        AccountId, CashTransferPurpose, CircuitAccounting, HistoricalCostBook,
    };
    use babylon_practice_contract::{
        OrganizerChoice, OrganizerCollectionMandate, OrganizerCollectionOutcome,
        OrganizerGiftConsent,
    };
    use babylon_tick::material_world::MaterialWorldRegister;
    use fixture::Session;

    fn partial_collection_session() -> Session {
        let foundation =
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds");
        let base = fixture::authored_session(foundation, fixture::config(), false, false);
        let catalog = base.catalog().clone();
        let mut material = base.material().state().clone();
        let CircuitAccounting::Monetary(economy) = &mut material.accounting else {
            panic!("monetary collection fixture");
        };
        let payer = catalog.aid_mandates[0].payer;
        let AccountId::Organization(organization) = payer else {
            panic!("existing captured organizational payer");
        };
        let total = economy
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow");
        // Conserved Designed opening allocation: the existing payer's six
        // micros become donor savings. Actual close alone produces the gift.
        economy
            .book
            .transfer_cash(
                payer,
                AccountId::Household(fixture::household()),
                fixture::money(6),
                CashTransferPurpose::PublicTransfer,
            )
            .expect("the fixture transfer stays funded");
        assert_eq!(
            economy
                .book
                .total_cash_and_reserves()
                .expect("the fixture book totals without overflow"),
            total
        );
        let costs = economy.costs.snapshot();
        economy.costs = HistoricalCostBook::open(
            &economy.book,
            costs.stocks,
            costs.freight,
            costs.equity,
            costs.equipment,
        )
        .expect("the fixture opens the authored source");
        let recurring = economy
            .recurring
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        recurring.household_purchases[0].target_closing_stock = 4;
        recurring.household_purchases[0].enabled = false;
        for row in &mut recurring.attendance {
            row.planned_hours = 0;
        }
        let mut config = fixture::config();
        let binding = &config.aid_bindings[0];
        config.collection = Some(OrganizerCollectionMandate {
            mandate_id: [93; 32],
            source_hash: [94; 32],
            actor_id: config.controlled_actor_id,
            contributor_id: binding.donor_contributor_id,
            household_principal_id: binding.donor_principal_id,
            organization_account_id: organization.as_bytes(),
            social_class_target: binding.social_class_target,
            labor_unit_id: catalog.aid_mandates[0].labor_unit_id.as_bytes(),
            cash_consent: OrganizerGiftConsent::Accept,
            initial_cash_micros: 8,
            maximum_cash_micros: 8,
            protected_cash_floor_micros: 2,
            collection_hours: 2,
        });
        fixture::try_session(
            foundation,
            &format!(
                "{}\n{}\n{}",
                fixture::MATERIAL,
                fixture::PRODUCTS,
                fixture::PRACTICE,
            ),
            fixture::Materials {
                catalog: catalog.into_definition(),
                state: material,
            },
            config,
        )
        .expect("the fixture opens a session")
    }

    fn current_view(register: &MaterialWorldRegister) -> OrganizerView {
        let config = register
            .organizer_config()
            .expect("the fixture register carries organizer config");
        babylon_practice_contract::organizer_view(
            config,
            register
                .organizer_state()
                .expect("the fixture register carries organizer state"),
            register
                .organizer_journal()
                .expect("the fixture register carries organizer journal"),
            config.controlled_actor_id,
        )
        .expect("the fixture call `organizer_view` succeeds for the authored inputs")
    }

    #[test]
    fn organizer_body_refuses_matching_namespace_without_attribution() {
        use babylon_graph::memory::MemoryGraph;
        use std::collections::HashMap;

        let session = partial_collection_session();
        let view = current_view(session.material());
        let mut graph = MemoryGraph::new();
        let actor = graph.add_node("ORGANIZATION").expect("actor");
        let contributor = graph.add_node("PARTICIPANT_BODY").expect("contributor");
        let body = graph
            .add_hyperedge("ORGANIZATION_BODY", &[actor, contributor])
            .expect("body");
        let names = HashMap::from([
            (actor, "wayne-organizing-collective".to_owned()),
            (contributor, "organizer-contributor-101".to_owned()),
        ]);
        let edges = HashMap::from([(
            body,
            format!("organizer-participant-body-{}", view.actor_id),
        )]);
        let resolver = StableElementResolver::seal(
            &graph,
            crate::national_economy::NATIONAL_SCENARIO_ID,
            &names,
            &edges,
        )
        .expect("sealed graph");
        assert_eq!(
            project_body(&graph, &resolver, &view, None),
            Ok(OrganizerBodyDisclosure::Unavailable),
            "a matching namespace is not source attribution"
        );
    }

    fn body_projection_graph(
        actor_id: u64,
        hidden: u64,
        partner_first: bool,
        with_body: bool,
    ) -> (MemoryGraph, StableElementResolver) {
        use std::collections::HashMap;
        let mut graph = MemoryGraph::new();
        let mut names = HashMap::new();
        let mut node = |name: String, kind: &str| {
            let id = graph.add_node(kind).expect("fixture node");
            names.insert(id, name);
            id
        };
        let actor = node("wayne-organizing-collective".into(), "ORGANIZATION");
        let partner = node("partner-private".into(), "ORGANIZATION");
        let first = node("organizer-contributor-101".into(), "PARTICIPANT_BODY");
        let second = node("organizer-contributor-102".into(), "PARTICIPANT_BODY");
        let hidden_node = node(
            format!("organizer-contributor-{hidden}"),
            "PARTICIPANT_BODY",
        );
        graph
            .update_node(
                partner,
                "private/balance",
                if hidden == 103 { 1.0 } else { 2.0 },
            )
            .expect("private partner data");
        let mut edges = HashMap::new();
        if partner_first {
            let id = graph
                .add_hyperedge("ORGANIZATION_BODY", &[partner, hidden_node])
                .expect("partner body");
            edges.insert(id, "partner-body".into());
        }
        if with_body {
            let id = graph
                .add_hyperedge("ORGANIZATION_BODY", &[actor, first, second, hidden_node])
                .expect("controlled body");
            edges.insert(id, format!("organizer-participant-body-{actor_id}"));
        }
        if !partner_first {
            let id = graph
                .add_hyperedge("ORGANIZATION_BODY", &[partner, hidden_node])
                .expect("partner body");
            edges.insert(id, "partner-body".into());
        }
        let resolver = StableElementResolver::seal(
            &graph,
            crate::national_economy::NATIONAL_SCENARIO_ID,
            &names,
            &edges,
        )
        .expect("sealed graph");
        (graph, resolver)
    }

    fn assert_body_projection_variants(
        snapshot: &mut OrganizerSnapshot,
        disclosed: &OrganizerBodyDisclosure,
        attribution: &OrganizerBodyAttribution,
    ) {
        use std::collections::HashMap;
        let OrganizerBodyDisclosure::Partial(part) = disclosed else {
            panic!("controlled body is partial")
        };
        let (other_graph, other_resolver) =
            body_projection_graph(snapshot.view.actor_id, 104, false, true);
        let other = project_body(
            &other_graph,
            &other_resolver,
            &snapshot.view,
            Some(attribution),
        )
        .expect("projection");
        assert_eq!(
            serde_json::to_vec(disclosed).expect("serialize"),
            serde_json::to_vec(&other).expect("serialize"),
            "hidden inputs do not affect disclosure"
        );
        let (reopened, reopened_resolver) =
            body_projection_graph(snapshot.view.actor_id, 104, true, true);
        let OrganizerBodyDisclosure::Partial(reopened_part) = project_body(
            &reopened,
            &reopened_resolver,
            &snapshot.view,
            Some(attribution),
        )
        .expect("reopened projection") else {
            panic!("body survives reopen")
        };
        assert_ne!(
            part.runtime_hyperedge_id,
            reopened_part.runtime_hyperedge_id
        );
        assert_eq!(
            (&part.scenario, &part.local_name, &part.contributors),
            (
                &reopened_part.scenario,
                &reopened_part.local_name,
                &reopened_part.contributors
            )
        );
        let (absent, absent_resolver) =
            body_projection_graph(snapshot.view.actor_id, 104, false, false);
        let absent_attribution =
            body_attribution_from_graph(&absent, &absent_resolver, snapshot.view.actor_id)
                .expect("attributed absence");
        assert_eq!(
            project_body(
                &absent,
                &absent_resolver,
                &snapshot.view,
                Some(&absent_attribution)
            ),
            Ok(OrganizerBodyDisclosure::KnownAbsent)
        );
        let mut unproven_view = snapshot.view.clone();
        let mut unproven = unproven_view.positions[0].clone();
        unproven.contributor_id = 104;
        unproven_view.positions.push(unproven);
        assert_eq!(
            project_body(
                &other_graph,
                &other_resolver,
                &unproven_view,
                Some(attribution)
            ),
            Ok(OrganizerBodyDisclosure::Unavailable),
            "a newly disclosed incidence needs its own attribution"
        );
        let unknown_graph = MemoryGraph::new();
        let unknown_resolver = StableElementResolver::seal(
            &unknown_graph,
            "unattributed",
            &HashMap::new(),
            &HashMap::new(),
        )
        .expect("other scenario can be sealed");
        assert_eq!(
            project_body(&unknown_graph, &unknown_resolver, &snapshot.view, None),
            Ok(OrganizerBodyDisclosure::Unavailable),
            "an unattributed source is not affirmative absence"
        );
        snapshot.body = disclosed.clone();
        let wire = serde_json::to_value(&snapshot).expect("projected snapshot serializes");
        assert_eq!(
            wire["body"]["Partial"]["runtime_hyperedge_id"],
            part.runtime_hyperedge_id
        );
        assert_eq!(wire["body"]["Partial"]["local_name"], part.local_name);
        assert_eq!(
            wire["body"]["Partial"]["contributors"],
            serde_json::json!([101, 102])
        );
    }

    #[test]
    fn organizer_body_projection_limits_disclosure() {
        use babylon_practice_contract::OrganizerPosition;

        let session = partial_collection_session();
        let mut snapshot = captured_organizer_snapshot(
            session.catalog(),
            session.material(),
            None,
            session.duration(),
        )
        .expect("the captured organizer situation is available");
        let wire = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert!(
            wire.get("body").is_some(),
            "body disclosure must be explicit"
        );
        assert!(
            wire.get("body_scope").is_some(),
            "body scope must be explicit"
        );

        snapshot.view.positions = [101, 102]
            .into_iter()
            .map(|contributor_id| OrganizerPosition {
                contributor_id,
                label: "Disclosed".into(),
                promised_hours: 1,
                concern: String::new(),
                objection: String::new(),
                review_condition: String::new(),
            })
            .collect();
        let (graph, resolver) = body_projection_graph(snapshot.view.actor_id, 103, false, true);
        let attribution = body_attribution_from_graph(&graph, &resolver, snapshot.view.actor_id)
            .expect("attributed opening");
        let disclosed = project_body(&graph, &resolver, &snapshot.view, Some(&attribution))
            .expect("projection");
        let OrganizerBodyDisclosure::Partial(part) = &disclosed else {
            panic!("controlled body is partial")
        };
        assert_eq!(part.contributors, [101, 102]);
        assert_eq!(
            part.local_name,
            format!("organizer-participant-body-{}", snapshot.view.actor_id)
        );
        assert_eq!(part.scenario, crate::national_economy::NATIONAL_SCENARIO_ID);
        assert_eq!(
            part.runtime_hyperedge_id,
            resolver
                .hyperedge_handle_by_local_name(&part.local_name)
                .expect("actual body")
                .0
        );
        assert_body_projection_variants(&mut snapshot, &disclosed, &attribution);
    }

    #[test]
    fn partial_detail_survives_later_ordinary_period_and_canonical_reopen() {
        let mut session = partial_collection_session();
        let accepted = fixture::commitment(&session, OrganizerChoice::Collect);
        let first = fixture::prepare(&session, Some(&accepted));
        let mut sink = CollectingSink::default();
        fixture::commit(&mut session, &mut sink, first);
        let original = session
            .material()
            .organizer_journal()
            .and_then(|journal| journal.latest())
            .expect("the fixture register carries organizer journal entries")
            .collection_receipts[0]
            .clone();
        assert_eq!(original.fact.requested_cash_micros, 8);
        assert_eq!(original.fact.collected_cash_micros, 4);
        assert_eq!(
            original.fact.outcome,
            OrganizerCollectionOutcome::PartiallyCollected,
        );
        assert_eq!(original.fact.performed_hours, 2);
        assert_eq!(original.fact.original_commitment_id, accepted.commitment_id);
        assert_eq!(
            collection_history(
                session
                    .material()
                    .organizer_journal()
                    .expect("the fixture register carries organizer journal"),
                &current_view(session.material()),
            ),
            vec![original.clone()],
        );
        let later = fixture::prepare(&session, None);
        fixture::commit(&mut session, &mut sink, later);
        let reopened = MaterialWorldRegister::decode_external(
            session.catalog(),
            session.material().canonical_bytes().to_vec(),
        )
        .expect("the committed canonical bytes decode");
        assert_eq!(reopened, *session.material());
        let journal = reopened
            .organizer_journal()
            .expect("the fixture register carries organizer journal");
        let view = current_view(&reopened);
        assert_eq!(view.period, 2);
        assert!(view
            .receipts
            .iter()
            .any(|row| row.period == 2 && row.choice == OrganizerChoice::Hold));
        assert!(view.receipts.iter().any(|row| {
            row.receipt_id == original.practice.receipt_id
                && row.period == original.fact.period
                && row.commitment_id == Some(accepted.commitment_id)
        }));
        assert_eq!(collection_history(journal, &view), vec![original]);
    }

    #[test]
    fn collection_projection_excludes_future_and_nonwindow_actual_facts() {
        let mut session = partial_collection_session();
        let opening_view = current_view(session.material());
        let accepted = fixture::commitment(&session, OrganizerChoice::Collect);
        let first = fixture::prepare(&session, Some(&accepted));
        let mut sink = CollectingSink::default();
        fixture::commit(&mut session, &mut sink, first);
        let reopened = MaterialWorldRegister::decode_external(
            session.catalog(),
            session.material().canonical_bytes().to_vec(),
        )
        .expect("the committed canonical bytes decode");
        let journal = reopened
            .organizer_journal()
            .expect("the fixture register carries organizer journal");
        assert_eq!(
            journal
                .periods
                .iter()
                .map(|entries| entries.collection_receipts.len())
                .sum::<usize>(),
            1
        );
        assert_eq!(collection_history(journal, &opening_view).len(), 0);
        // Restrict only the presentation window, never the canonical successful
        // receipt. A fact outside retained practice IDs must not be disclosed.
        let mut no_retained_receipts = current_view(&reopened);
        no_retained_receipts.receipts.clear();
        assert_eq!(collection_history(journal, &no_retained_receipts).len(), 0);
    }
}
