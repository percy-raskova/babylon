//! Short card copy and dated navigation derived from the admitted view.
use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::{OrganizerReport, OrganizerView};
use std::fmt::Write as _;

use super::presentation;
use super::scene::OrganizerSubject;
use super::ui::{OrganizerAction, Scope};
use super::workspace;
use super::{OrganizerClient, OrganizerInspector, RequestKind};
use crate::observer::SessionPhase;
use crate::observer::{ObservationContext, ObserverSession, Perspective};
use crate::observer_controls::ControlAvailability;
use crate::observer_ui::ObserverCommand;
use crate::organizer::workspace::{
    ChoiceAvailability, ChoiceComparison, DispatchCoverage, DispatchDestination, DispatchRows,
    HourUse, PossibleBenefit, PracticeChoice, RoutineEffect,
};
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerGiftConsent};

/// Current earned subject knowledge for World; broad production remains undisclosed.
pub(crate) fn world_reports(client: &OrganizerClient, session: &ObserverSession) -> Option<String> {
    workspace::resources(client, session)?;
    let view = client.view.as_ref()?;
    let mut text = String::from("Earned reports · open Evidence to read");
    let mut reports: Vec<_> = view
        .observations
        .iter()
        .filter(|item| {
            item.actor_id == view.actor_id
                && view.knows_report_subject(item)
                && item.observed_period <= session.viewed_tick
                && item.acquired_period <= session.viewed_tick
        })
        .collect();
    reports.sort_by_key(|item| {
        (
            item.acquired_period,
            item.observed_period,
            item.observation_id,
        )
    });
    if reports.is_empty() {
        text.push_str("\nNo acquired report is available here. Open the known subject in the Archive for earlier evidence.");
    }
    for item in reports.iter().rev().take(2) {
        let _ = write!(
            text,
            "\n{}\n{}\nSource: {}",
            presentation::report_caption(item),
            presentation::report(&item.report),
            presentation::partner(view, item.source_actor_id)
        );
    }
    text.push_str(
        "\nEach report covers the facts its named source shared. The wider production circuit remains undisclosed.",
    );
    Some(text)
}

pub(super) fn availability(term: ChoiceAvailability) -> String {
    match term {
        ChoiceAvailability::Reviewable => "Available to review".into(),
        ChoiceAvailability::Historical => "History · return live to decide".into(),
        ChoiceAvailability::Complete => "Campaign complete".into(),
        ChoiceAvailability::Busy => "Awaiting committed state".into(),
        ChoiceAvailability::Accepted { resolves_period } => {
            format!("Ruling accepted for P{resolves_period}")
        }
        ChoiceAvailability::Refused(reason) => presentation::refusal(reason).into(),
        ChoiceAvailability::MissingTerms => "Terms unavailable · refresh the situation".into(),
        ChoiceAvailability::PendingAid {
            admitted_period,
            dispatch_period,
        } => format!("Route pending · admitted P{admitted_period}, dispatch P{dispatch_period}"),
        ChoiceAvailability::PeriodOverflow => "Resolution period unavailable".into(),
    }
}

fn aid_card_terms(view: &OrganizerView, choice: &PracticeChoice) -> Option<String> {
    use babylon_persistence::runtime_session::{
        OrganizerAidTransportPreview, OrganizerAllocation, OrganizerGiftConsent,
    };
    let OrganizerAllocation::Aid {
        food_quantity,
        cash_micros,
    } = choice.allocation
    else {
        return None;
    };
    let aid = choice.aid?;
    let name = choice
        .partner
        .map_or("Partner attribution unavailable", |p| p.label);
    let hours = aid
        .food
        .as_ref()
        .and_then(|f| f.fulfillment_hours_per_unit.checked_mul(food_quantity));
    let route = aid
        .food
        .as_ref()
        .map_or("food terms unavailable", |f| match f.transport {
            OrganizerAidTransportPreview::Local => "local handoff",
            OrganizerAidTransportPreview::Routed { .. } => "freight · delay and loss possible",
        });
    let parcels = super::partner_copy::parcel_label(food_quantity);
    if matches!(choice.availability, ChoiceAvailability::PendingAid { .. }) {
        return Some(format!(
            "Cost: {} {parcels} + {} · unsubmitted draft\nPartner: {name}\nTiming: {route} · earlier support still open\nRoutine: current authorization retained\nOutcome: review blocked until the earlier route closes",
            crate::observer_ui::grouped(food_quantity),
            crate::human_numbers::currency(cash_micros)
        ));
    }
    let cash = if aid.cash_receiving_consent == OrganizerGiftConsent::Refuse {
        "cash receiving refused"
    } else {
        "cash assessed at close"
    };
    let routine = if choice.routine == RoutineEffect::RemainsPaused {
        "Routine stays paused."
    } else {
        "Displaces routine once."
    };
    let timing = choice
        .resolves_period
        .map_or_else(|| "unknown".into(), |period| format!("P{period}"));
    let mut partner = format!("Partner: {name}");
    if let Some(report) = aid_food_report(view, choice) {
        let _ = write!(partner, "\n{report}");
    }
    Some(format!(
        "Cost: {} {parcels} + {}; up to {} fulfillment h + {} possible coordination h\n{partner}\nTiming: {timing} · {route}\nRoutine: {routine}\nOutcome: {cash}; delivery and participation remain independent",
        crate::observer_ui::grouped(food_quantity),
        crate::human_numbers::currency(cash_micros),
        hours.map_or_else(|| "unknown".into(), crate::observer_ui::grouped),
        crate::observer_ui::grouped(aid.coordination_hours)
    ))
}

/// What the recipient of an aid choice last shared about its food, when the choice names it.
fn aid_food_report(view: &OrganizerView, choice: &PracticeChoice) -> Option<String> {
    let aid = choice.aid?;
    presentation::aid_recipient(view, aid)
        .is_some_and(|option| {
            choice
                .partner
                .is_some_and(|partner| partner.actor_id == option.partner_actor_id)
        })
        .then(|| super::partner_copy::aid_food_report(view, aid))
}

/// Explain a blocked selected route beside its Review control.
pub(super) fn review_reason(
    client: &OrganizerClient,
    comparison: Option<&ChoiceComparison>,
) -> String {
    let Some(comparison) = comparison else {
        return String::new();
    };
    let Some(selected) = comparison
        .all_practices
        .iter()
        .find(|row| row.choice == comparison.draft_choice)
    else {
        return String::new();
    };
    let saving = if !client.draft_writable {
        "Draft saving unavailable; these amounts remain unsubmitted."
    } else if client.draft_dirty {
        "Draft changes awaiting save; these amounts remain unsubmitted."
    } else {
        "Amounts are a saved, unsubmitted draft."
    };
    match selected.availability {
        ChoiceAvailability::PendingAid {
            admitted_period,
            dispatch_period,
        } => format!(
            "Review blocked on this route: earlier support is open (admitted P{admitted_period}, dispatch P{dispatch_period}). {saving}"
        ),
        ChoiceAvailability::Reviewable => super::amount_editor::allocation(client)
            .err()
            .unwrap_or_default(),
        blocked => format!("Review unavailable: {}. {saving}", availability(blocked)),
    }
}

/// What a declaration that only studies its node next period gains.
const DOCTRINE_STUDY_BENEFIT: &str =
    "The hours go toward the node and are kept; we hold it once they are all paid.";

pub(super) fn terms(view: &OrganizerView, choice: &PracticeChoice) -> String {
    if let Some(terms) = aid_card_terms(view, choice) {
        return terms;
    }
    let parties = match (choice.target, choice.partner, &choice.contact) {
        _ if matches!(
            choice.benefit,
            PossibleBenefit::Agitation | PossibleBenefit::Engagement
        ) =>
        {
            "No named party; the act addresses a hex".into()
        }
        _ if matches!(
            choice.benefit,
            PossibleBenefit::Doctrine | PossibleBenefit::DoctrineStudy
        ) =>
        {
            "Our own organization alone".into()
        }
        (_, _, Some(contact)) => format!("Reach a household at {contact}"),
        (Some(target), Some(partner), None) if partner.subject != Some(target.subject) => {
            format!("At {} · with {}", target.label, partner.label)
        }
        (Some(target), Some(_), None) => format!("With {}", target.label),
        (Some(target), None, None) => format!("From {}", target.label),
        (None, Some(partner), None) => format!("With {}", partner.label),
        _ => "Party attribution unavailable".into(),
    };
    let cost = choice.hours.map_or_else(
        || "Hours unknown".into(),
        |hours| {
            let hours = crate::observer_ui::grouped(hours);
            match choice.hour_use {
                HourUse::Organizer => format!(
                    "{hours} of {} organizer-hours",
                    crate::observer_ui::grouped(choice.available_hours)
                ),
                HourUse::SharedMaterial => format!("{hours} shared material hours"),
                HourUse::LaterCoordination => format!("{hours} later coordination hours"),
            }
        },
    );
    let routine = match choice.routine {
        RoutineEffect::ReplacesOnce => "Replaces neighborhood work once",
        RoutineEffect::RemainsPaused => "Neighborhood work stays paused",
        RoutineEffect::Continues => "Continues neighborhood work",
        RoutineEffect::Pauses => "Pauses neighborhood work",
        RoutineEffect::Resumes => "Resumes neighborhood work",
    };
    let benefit = benefit_text(view, choice);
    let resolution = choice.resolves_period.map_or_else(
        || "Resolution unknown".into(),
        |period| format!("Resolves P{period}"),
    );
    format!(
        "Cost: {cost}\nPartner: {parties}\nTiming: {resolution}\nRoutine: {routine}\nOutcome: {benefit}"
    )
}

/// What the act may bring about, as the card's outcome line states it.
fn benefit_text(view: &OrganizerView, choice: &PracticeChoice) -> String {
    use babylon_persistence::runtime_session::OrganizerAllocation;
    match choice.benefit {
        PossibleBenefit::Report {
            observed_period: Some(period),
        } => format!("P{period} report if the partner participates."),
        PossibleBenefit::Report {
            observed_period: None,
        } => "No completed-period report yet.".into(),
        PossibleBenefit::WorkplaceContact => {
            "May renew report sharing if the committee participates.".into()
        }
        PossibleBenefit::NeighborhoodContact => "Contact if the group participates.".into(),
        PossibleBenefit::Collection => choice.collection.map_or_else(
            || "Collection terms unknown.".into(),
            |row| {
                format!(
                    "Voluntary gift up to {} after protected needs.",
                    crate::human_numbers::currency(match choice.allocation {
                        OrganizerAllocation::Collection { target_cash_micros } =>
                            target_cash_micros,
                        _ => row.maximum_cash_micros,
                    })
                )
            },
        ),
        PossibleBenefit::LocalGift | PossibleBenefit::RemoteGift => choice.aid.map_or_else(
            || "Gift terms unknown.".into(),
            |row| {
                format!(
                    "Offer up to {} units; delivery and later cooperation are separate.",
                    crate::observer_ui::grouped(row.maximum_quantity)
                )
            },
        ),
        PossibleBenefit::Hearing => {
            "Each group decides whether to attend and what its delegate may agree to.".into()
        }
        PossibleBenefit::ReviewContact => {
            "One household in the named position hears from you; the county's session records who was reached.".into()
        }
        PossibleBenefit::StrikeCall => {
            "Each household there decides whether to stop; the owners give way once a stoppage costs them more than a year of what is asked.".into()
        }
        PossibleBenefit::StrikeWithdrawal => "The call ends; whoever stopped goes back.".into(),
        PossibleBenefit::Campaign => {
            "The households our campaign reaches know the programme when the county counts.".into()
        }
        PossibleBenefit::WorkplaceInvestigation => {
            "What a call there would cost the employer and the strikers becomes known to us.".into()
        }
        PossibleBenefit::CountyContact => {
            "The households there ready to act with us are invited; those that join make it a place to call.".into()
        }
        PossibleBenefit::Doctrine => {
            "We hold the node from next period; it opens what it grants and takes its upkeep."
                .into()
        }
        PossibleBenefit::DoctrineStudy => DOCTRINE_STUDY_BENEFIT.into(),
        PossibleBenefit::Agitation => format!(
            "{}. It rises at this hex and next door, and fades each period; a ready workplace reaches further and can back a call.",
            readiness(view, choice.choice)
        ),
        PossibleBenefit::Engagement => {
            "Captured materiel joins our deck; members lost are killed or held, and the State's reserve stays out for a while.".into()
        }
        PossibleBenefit::PauseRoutine => "Paused until explicitly resumed.".into(),
        PossibleBenefit::NoPractice => "No neighborhood practice will run.".into(),
    }
}

/// The readiness an act of agitation would add to, as its card states it (PER-56): the stock at the act's
/// own place, and the workplace's too where the act is in the neighbourhood, each out of the most a hex holds.
fn readiness(view: &OrganizerView, choice: OrganizerChoice) -> String {
    let (OrganizerChoice::Agitate { site }, Some(notice)) = (choice, view.agitation) else {
        return "Readiness unknown".into();
    };
    let cap = babylon_practice_contract::AGITATION_READINESS_CAP;
    let workplace = format!("workplace {} of {cap}", notice.workplace_readiness);
    if site == notice.neighbourhood_cell {
        format!(
            "Readiness: neighbourhood {} of {cap} · {workplace}",
            notice.neighbourhood_readiness
        )
    } else {
        format!("Readiness: {workplace}")
    }
}

/// A collapsed choice keeps its captured parties and cost readable.
pub(super) fn compact_terms(view: &OrganizerView, choice: &PracticeChoice) -> String {
    let terms = terms(view, choice);
    let cost = terms.lines().next().unwrap_or("Cost: unavailable");
    // An act of agitation addresses a hex, not a party: its card states the readiness there.
    if choice.benefit == PossibleBenefit::Agitation {
        return format!("{cost}\n{}", readiness(view, choice.choice));
    }
    // A choice names the parties it has: one with no partner, or no target, says nothing of it.
    let parties: Vec<_> = [
        choice
            .target
            .map(|target| format!("Target: {}", target.label)),
        choice
            .partner
            .map(|partner| format!("Partner: {}", partner.label)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut compact = cost.to_owned();
    if !parties.is_empty() {
        let _ = write!(compact, "\n{}", parties.join(" · "));
    }
    // An aid choice shows what its recipient shared before the player selects it.
    if let Some(report) = aid_food_report(view, choice) {
        let _ = write!(compact, "\n{report}");
    }
    compact
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Destination {
    Detail(DispatchDestination),
    Subject(OrganizerSubject),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DatedLink {
    campaign: CampaignId,
    epoch: Option<u64>,
    durable_tick: u64,
    perspective: Perspective,
    period: u64,
    generation: u64,
    pub(super) destination: Destination,
}

impl DatedLink {
    pub(super) fn new(session: &ObserverSession, period: u64, destination: Destination) -> Self {
        let scope = session.context();
        Self {
            campaign: scope.campaign,
            epoch: session.lifecycle_epoch(),
            durable_tick: session.durable_tick,
            perspective: scope.perspective,
            period,
            generation: scope.generation,
            destination,
        }
    }
    pub(super) fn current(self, session: &ObserverSession) -> bool {
        session.accepts(&ObservationContext {
            campaign: self.campaign,
            perspective: self.perspective,
            tick: self.period,
            generation: self.generation,
        }) && self.epoch == session.lifecycle_epoch()
            && self.durable_tick == session.durable_tick
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Bulletin {
    pub heading: String,
    pub copy: String,
    pub links: Vec<(String, DatedLink)>,
    pub compact: bool,
}

impl Bulletin {
    fn link(&mut self, session: &ObserverSession, period: u64, caption: String, dest: Destination) {
        let link = (caption, DatedLink::new(session, period, dest));
        if !self.links.contains(&link) {
            self.links.push(link);
        }
    }

    fn encounters(&mut self, session: &ObserverSession, period: u64, rows: &DispatchRows) {
        for row in &rows.encounters {
            let _ = writeln!(
                self.copy,
                "CITY PD VISIT · PERIOD {}\nA public venue check-in records City PD visiting {}. Organizer presence and police knowledge remain unknown.",
                row.encounter.resolve_period, row.subject.label
            );
            self.link(
                session,
                period,
                "Public venue record".into(),
                Destination::Detail(row.destination),
            );
            self.link(
                session,
                period,
                row.subject.label.into(),
                Destination::Subject(row.subject.subject),
            );
        }
    }

    fn rows(
        &mut self,
        session: &ObserverSession,
        view: &OrganizerView,
        period: u64,
        rows: &DispatchRows,
    ) {
        for row in &rows.practices {
            let receipt = row.receipt;
            if let Some(partner) = row
                .partner
                .filter(|partner| receipt.partner_actor_id == Some(partner.actor_id))
            {
                if let Some(subject) = partner.subject {
                    self.link(
                        session,
                        period,
                        partner.label.into(),
                        Destination::Subject(subject),
                    );
                }
            }
            if let Some(row) = row.aid {
                use babylon_persistence::runtime_session::OrganizerFoodDelivery;
                let moved =
                    crate::observer_ui::grouped(row.support.material_postings.dispatched_quantity);
                let status = match row.support.status {
                    OrganizerFoodDelivery::NotRequested => "no food selected".into(),
                    OrganizerFoodDelivery::ReceivingRefused => "food receiving refused".into(),
                    OrganizerFoodDelivery::AwaitingDelivery => "awaiting delivery".into(),
                    OrganizerFoodDelivery::TerminalFailure => "food failed".into(),
                    OrganizerFoodDelivery::Granted { granted_quantity } => {
                        format!("{} granted", crate::observer_ui::grouped(granted_quantity))
                    }
                };
                let _ = writeln!(self.copy, "{moved} units dispatched · {status}");
            }
            self.link(
                session,
                period,
                "Practice receipt".into(),
                Destination::Detail(row.destination),
            );
        }
        // A visit by the police stands before the partners' reports, which can run long.
        self.encounters(session, period, rows);
        for row in &rows.reports {
            let observation = row.observation;
            if let OrganizerReport::Partner { facts, .. } = &observation.report {
                if super::partner_copy::prior(view, observation, period, facts)
                    .is_some_and(|(_, old)| old == facts)
                {
                    continue;
                }
            }
            let _ = writeln!(
                self.copy,
                "{} · report observed P{}, acquired P{}\n{} · {}\n{}",
                row.source.label,
                observation.observed_period,
                observation.acquired_period,
                presentation::report_kind(&observation.report),
                presentation::report_origin(observation),
                presentation::report(&observation.report)
            );
            self.link(
                session,
                period,
                format!("Read {}", presentation::report_caption(observation)),
                Destination::Detail(row.destination),
            );
        }
    }
}

fn arrival_warning(client: &OrganizerClient, period: u64) -> Option<String> {
    use babylon_persistence::runtime_session::OrganizerAidTransportPreview;
    let view = client.view.as_ref()?;
    if view.period != period || !view.standing.authorized {
        return None;
    }
    let pending = client.pending_aid.iter().find(|row| {
        row.response.is_none()
            && row.dispatch_period <= period
            && row.dispatch_support.material_postings.dispatched_quantity > row.lost_quantity
    })?;
    let terms = client.aid.iter().find(|terms| {
        terms.period == period
            && terms.kind == pending.kind
            && terms.mandate_id == pending.mandate_id
            && terms.good_id == pending.good_id
            && terms.unit_id == pending.unit_id
    });
    let earliest = terms.and_then(|terms| match &terms.food.as_ref()?.transport {
        OrganizerAidTransportPreview::Routed { stages, .. } if !stages.is_empty() => stages
            .iter()
            .try_fold(pending.dispatch_period, |at, stage| {
                at.checked_add(u64::from(stage.travel_periods))
            }),
        _ => None,
    });
    let window = earliest.map_or_else(
        || "Arrival period unknown.".into(),
        |at| format!("Earliest possible arrival P{at}. Delay or loss can change the outcome."),
    );
    Some(format!(
        "Food is in transit from P{}. {window} Coordination on arrival can compete with routine hours. Open Direction / routine to review Pause.",
        pending.dispatch_period
    ))
}

/// The region that broke away this period, with the way to what its loss does at home.
fn tell_abroad(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = super::abroad::page_at(&scope.client, period);
    let Some(news) = page.and_then(super::abroad::news) else {
        return;
    };
    let _ = writeln!(bulletin.copy, "{news}");
    bulletin.link(
        &scope.session,
        period,
        "Read what the loss does here".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Abroad)),
    );
}

/// Once a year, what farming has done to the soil, with the way to the places it wore most.
fn tell_land(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = super::land::page_at(&scope.client, period);
    let Some(news) = page.and_then(super::land::news) else {
        return;
    };
    let _ = writeln!(bulletin.copy, "{news}");
    bulletin.link(
        &scope.session,
        period,
        "Read what the land has left".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Land)),
    );
}

pub(super) fn bulletin(scope: &Scope) -> Bulletin {
    let Some(dispatch) = workspace::dispatch(&scope.client, scope.session.viewed_tick) else {
        return Bulletin {
            heading: "Period dispatch".into(),
            copy: "Awaiting the period record.".into(),
            ..Bulletin::default()
        };
    };
    let mut bulletin = Bulletin {
        heading: format!("Period {} dispatch", dispatch.period),
        compact: dispatch.coverage == DispatchCoverage::Opening
            && dispatch.current.reports.is_empty()
            && dispatch.current.encounters.is_empty(),
        ..Bulletin::default()
    };
    let live = scope
        .client
        .view
        .as_ref()
        .filter(|view| view.period == dispatch.period);
    for news in live.map(super::strike_sites::won_news).unwrap_or_default() {
        let _ = writeln!(bulletin.copy, "{news}");
    }
    let pay_cuts = live.map(super::pay_cuts::news).unwrap_or_default();
    for news in &pay_cuts.ours {
        let _ = writeln!(bulletin.copy, "{news}");
    }
    tell_abroad(scope, dispatch.period, &mut bulletin);
    tell_land(scope, dispatch.period, &mut bulletin);
    let _ = writeln!(
        bulletin.copy,
        "{}",
        presentation::dispatch_practices(&dispatch)
    );
    if let Some(news) = live.and_then(super::strike_sites::standing_news) {
        let _ = writeln!(bulletin.copy, "{news}");
    }
    for news in &pay_cuts.others {
        let _ = writeln!(bulletin.copy, "{news}");
    }
    for (caption, board) in pay_cuts.boards {
        bulletin.link(
            &scope.session,
            dispatch.period,
            caption.into(),
            Destination::Detail(board),
        );
    }
    let unlinked = scope.client.aid_resolutions.iter().filter(|resolution| {
        !dispatch
            .current
            .practices
            .iter()
            .any(|row| row.aid == Some(*resolution))
    });
    let support = super::developments::current_support(unlinked, dispatch.period);
    if !support.is_empty() {
        let _ = writeln!(bulletin.copy, "{support}");
    }
    if let Some(warning) = arrival_warning(&scope.client, dispatch.period) {
        let _ = writeln!(bulletin.copy, "{warning}");
        bulletin.link(
            &scope.session,
            dispatch.period,
            "Review routine / Pause".into(),
            Destination::Detail(DispatchDestination::Inspector(
                OrganizerInspector::Direction,
            )),
        );
    }
    if dispatch.coverage == DispatchCoverage::ArchiveRequired {
        bulletin.link(
            &scope.session,
            dispatch.period,
            "Open practice Archive".into(),
            Destination::Detail(dispatch.missing_receipts),
        );
    }
    if let Some(view) = scope.client.view.as_ref() {
        bulletin.rows(&scope.session, view, dispatch.period, &dispatch.current);
    }
    bulletin.copy.truncate(bulletin.copy.trim_end().len());
    if !dispatch.history.practices.is_empty()
        || !dispatch.history.reports.is_empty()
        || !dispatch.history.encounters.is_empty()
    {
        bulletin.link(
            &scope.session,
            dispatch.period,
            "Dated history".into(),
            Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Receipts)),
        );
    }
    bulletin
}

/// Why a visible control cannot be used now, in the player's words.
pub(super) fn unavailable_message(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> &'static str {
    match action {
        OrganizerAction::Advance => {
            if let ControlAvailability::Disabled(reason) =
                crate::observer_controls::campaign_availability(ObserverCommand::Step, session)
            {
                return reason;
            }
        }
        OrganizerAction::KeepPlaying => {
            if let ControlAvailability::Disabled(reason) =
                crate::observer_controls::campaign_availability(
                    ObserverCommand::KeepPlaying,
                    session,
                )
            {
                return reason;
            }
        }
        OrganizerAction::KeepEvidence => {
            return client
                .can_keep_evidence(session)
                .err()
                .unwrap_or("This report cannot be retained.")
        }
        OrganizerAction::RemoveReference => {
            return client
                .can_remove_reference(session)
                .err()
                .unwrap_or("No saved reference is selected.")
        }
        OrganizerAction::PreviousEvidence | OrganizerAction::NextEvidence => {
            return "No other report is available in that direction."
        }
        _ => {}
    }
    if session.viewed_tick != session.durable_tick {
        "Return Live before changing the organization's commitments."
    } else if session.phase == SessionPhase::Complete {
        "This campaign is complete. Its reports and practice receipts remain available."
    } else if client
        .pending
        .as_ref()
        .is_some_and(|pending| pending.kind == RequestKind::Submit)
    {
        "Waiting for durable acceptance of this ruling. Refresh its status after the response."
    } else if client.commitment.is_some() {
        "A ruling is already accepted for this period. Advance or inspect its status."
    } else if matches!(action, OrganizerAction::Choose(OrganizerChoice::Collect))
        || client.choice() == OrganizerChoice::Collect
    {
        if client
            .collection_preview()
            .is_some_and(|terms| terms.cash_consent == OrganizerGiftConsent::Refuse)
        {
            "The household independently refused cash consent. Other work does not grant that permission."
        } else {
            "Refresh the current attributed collection terms before reviewing this ruling."
        }
    } else {
        "Wait for the committed situation or review the selected approach."
    }
}

#[cfg(test)]
mod arrival_tests {
    use super::arrival_warning;
    use super::OrganizerClient;
    use babylon_persistence::runtime_session::OrganizerSnapshot;
    #[test]
    fn actual_pending_food_warns_on_its_original_route_only_while_a_response_can_occur() {
        let snapshot: OrganizerSnapshot = serde_json::from_str(include_str!(
            "../../../babylon-persistence/tests/fixtures/national_organizer_pending_v20.json"
        ))
        .expect("captured dispatch");
        let mut client = OrganizerClient {
            view: Some(snapshot.view),
            aid: snapshot.aid,
            pending_aid: snapshot.pending_aid,
            ..OrganizerClient::default()
        };
        let warning = arrival_warning(&client, 1).expect("open food with active routine");
        assert!(
            warning.contains("Earliest possible arrival P2") && warning.contains("Pause"),
            "{warning}"
        );
        assert!(arrival_warning(&client, 0).is_none());
        client.view.as_mut().expect("view").standing.authorized = false;
        assert!(arrival_warning(&client, 1).is_none());
        client.view.as_mut().expect("view").standing.authorized = true;
        client.pending_aid[0].lost_quantity = 1;
        assert!(arrival_warning(&client, 1).is_none());
    }
}
