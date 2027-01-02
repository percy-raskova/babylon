//! Short card copy and dated navigation derived from the admitted view.
use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::{OrganizerReport, OrganizerView};
use babylon_practice_contract::OrganizerMemberHours;
use std::fmt::Write as _;

use super::presentation;
use super::scene::OrganizerSubject;
use super::tenants::HomesNews;
use super::ui::{OrganizerAction, Scope};
use super::workspace;
use super::{OrganizerClient, OrganizerInspector, RequestKind};
use crate::dispatch::Dispatch;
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
    let mut text = String::from("Earned reports");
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
    for item in reports.iter().rev().take(3) {
        let _ = write!(
            text,
            "\n\n{} (Period {})",
            presentation::report_news(
                presentation::partner(view, item.source_actor_id),
                &item.report
            ),
            item.observed_period
        );
    }
    text.push_str(
        "\n\nEvidence holds their figures. The rest of what is made and moved here is not known to us.",
    );
    Some(text)
}

pub(super) fn availability(term: ChoiceAvailability) -> String {
    match term {
        ChoiceAvailability::Reviewable => "Ready to do".into(),
        ChoiceAvailability::Historical => "This is the past · go back to now to decide".into(),
        ChoiceAvailability::Complete => "Campaign complete".into(),
        ChoiceAvailability::Busy => "The period is playing out".into(),
        ChoiceAvailability::Waiting => "One moment".into(),
        ChoiceAvailability::Accepted { resolves_period } => {
            format!("Set for period {resolves_period}")
        }
        ChoiceAvailability::OtherSet { resolves_period } => {
            format!("Something else is set for period {resolves_period}")
        }
        ChoiceAvailability::Refused(reason) => presentation::refusal(reason).into(),
        ChoiceAvailability::MissingTerms => "We do not know the terms yet".into(),
        ChoiceAvailability::PendingAid {
            admitted_period,
            dispatch_period,
        } => format!("Route pending · admitted P{admitted_period}, dispatch P{dispatch_period}"),
        ChoiceAvailability::PeriodOverflow => "The game has no period after this one".into(),
    }
}

/// Whether the plan on the table still waits for us to confirm it. Without that, Advance runs the routine.
fn waits_for_us(term: ChoiceAvailability, choice: OrganizerChoice) -> bool {
    term == ChoiceAvailability::Reviewable && choice != OrganizerChoice::Hold
}

/// How the plan on the table stands.
pub(super) fn plan_standing(term: ChoiceAvailability, choice: OrganizerChoice) -> String {
    if waits_for_us(term, choice) {
        "Not confirmed yet".into()
    } else {
        availability(term)
    }
}

/// What Advance does while the plan on the table waits for us, or nothing where none does.
pub(super) fn unconfirmed(comparison: Option<&workspace::ChoiceComparison>) -> &'static str {
    let waits = comparison.is_some_and(|choices| {
        choices.alternatives.iter().any(|term| {
            term.choice == choices.draft_choice && waits_for_us(term.availability, term.choice)
        })
    });
    if waits {
        "This plan isn't confirmed. Advance now, and our routine runs instead."
    } else {
        ""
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
        .map_or("someone we have not named", |p| p.label);
    let hours = aid
        .food
        .as_ref()
        .and_then(|f| f.fulfillment_hours_per_unit.checked_mul(food_quantity));
    let route = aid
        .food
        .as_ref()
        .map_or("no word yet on the food", |f| match f.transport {
            OrganizerAidTransportPreview::Local => "handed over nearby",
            OrganizerAidTransportPreview::Routed { .. } => "by freight, which can be late or lost",
        });
    let parcels = super::partner_copy::parcel_label(food_quantity);
    if matches!(choice.availability, ChoiceAvailability::PendingAid { .. }) {
        return Some(format!(
            "Cost: {} {parcels} + {}\nWho: With {name}\nDone: {route} · what we sent before is still on its way\nRoutine: Our neighborhood work goes on\nWhat it may bring: we can send more once the last one is in",
            crate::observer_ui::grouped(food_quantity),
            crate::human_numbers::money(cash_micros)
        ));
    }
    let cash = if aid.cash_receiving_consent == OrganizerGiftConsent::Refuse {
        "they take no cash"
    } else {
        "the cash settles when the period closes"
    };
    let routine = if choice.routine == RoutineEffect::RemainsPaused {
        "Our routine stays paused"
    } else {
        "Our neighborhood work waits this once"
    };
    let timing = choice.resolves_period.map_or_else(
        || "unknown".into(),
        |period| format!("when period {period} closes"),
    );
    let mut partner = format!("Who: With {name}");
    if let Some(report) = aid_food_report(view, choice) {
        let _ = write!(partner, "\n{report}");
    }
    Some(format!(
        "Cost: {} {parcels} + {}; up to {} hours to deliver it, and {} more if they work with us\n{partner}\nDone: {timing} · {route}\nRoutine: {routine}\nWhat it may bring: {cash}; whether it arrives, and whether they join in, are not ours to decide",
        crate::observer_ui::grouped(food_quantity),
        crate::human_numbers::money(cash_micros),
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

/// Why the plan as it stands cannot be looked over and confirmed, beside the control that does it.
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
        "Your plan cannot be saved now, and it is not confirmed."
    } else if client.draft_dirty {
        "Saving your plan. It is not confirmed."
    } else {
        "Your plan is saved. It is not confirmed."
    };
    match selected.availability {
        ChoiceAvailability::PendingAid {
            admitted_period,
            dispatch_period,
        } => format!(
            "We cannot send more yet: what we set in period {admitted_period} is still on its way (it leaves in period {dispatch_period}). {saving}"
        ),
        ChoiceAvailability::Reviewable => super::amount_editor::allocation(client)
            .err()
            .unwrap_or_default(),
        // A set plan is not held up: its card says the period it is set for.
        ChoiceAvailability::Accepted { .. }
        | ChoiceAvailability::OtherSet { .. }
        | ChoiceAvailability::Busy
        | ChoiceAvailability::Waiting => String::new(),
        blocked => format!(
            "We cannot confirm this now: {}. {saving}",
            availability(blocked).trim_end_matches('.')
        ),
    }
}

/// What a declaration that only studies its node next period gains.
const DOCTRINE_STUDY_BENEFIT: &str =
    "The hours go toward it and are kept. We hold it once they are all paid.";

/// Whom an act that names no party reaches: the people of its place, or our own organization alone.
fn whom_it_reaches(view: &OrganizerView, choice: OrganizerChoice) -> Option<String> {
    if let Some(workplace) = babylon_practice_contract::county_act_workplace(choice) {
        return Some(format!(
            "The people at {}",
            super::organize_sites::workplace_name(view, workplace)
        ));
    }
    if let Some(act) = babylon_practice_contract::tenant_act(choice) {
        return Some(format!(
            "The tenants of {}",
            super::tenants::landlord_name(view, act.landlord)
        ));
    }
    Some(match workspace::placed(view, choice) {
        workspace::AGITATE_AT_WORKPLACE
        | OrganizerChoice::CallStrike {
            workplace: None, ..
        } => "Everyone at our workplace".into(),
        OrganizerChoice::CallStrike { workplace, .. } => format!(
            "Everyone at {}",
            super::strike_sites::workplace_name(view, workplace)
        ),
        workspace::AGITATE_IN_NEIGHBOURHOOD | OrganizerChoice::Canvass { .. } => {
            "Everyone in our neighborhood".into()
        }
        OrganizerChoice::Agitate { .. } | OrganizerChoice::Engage(_) => "Whoever is there".into(),
        OrganizerChoice::WithdrawStrike
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::MoveBill { .. } => "Our own organization, alone".into(),
        _ => return None,
    })
}

pub(super) fn terms(view: &OrganizerView, choice: &PracticeChoice) -> String {
    if let Some(terms) = aid_card_terms(view, choice) {
        return terms;
    }
    let reached = whom_it_reaches(view, choice.choice);
    let parties = match (choice.target, choice.partner, &choice.contact) {
        _ if reached.is_some() => reached.unwrap_or_default(),
        (_, _, Some(contact)) => format!("Reach a household at {contact}"),
        (Some(target), Some(partner), None) if partner.subject != Some(target.subject) => {
            format!("At {} · with {}", target.label, partner.label)
        }
        (Some(target), Some(_), None) => format!("With {}", target.label),
        (Some(target), None, None) => format!("From {}", target.label),
        (None, Some(partner), None) => format!("With {}", partner.label),
        _ => "Not known".into(),
    };
    let cost = choice.hours.map_or_else(
        || "Hours unknown".into(),
        |hours| {
            let counted = crate::observer_ui::grouped(hours);
            match choice.hour_use {
                HourUse::Organizer => {
                    super::presentation::cost(choice.choice, hours, choice.available_hours)
                }
                HourUse::SharedMaterial => super::presentation::shared_hours(hours),
                HourUse::LaterCoordination => format!("{counted} later coordination hours"),
            }
        },
    );
    // What it uses up beside its hours, on the same line as they are.
    let cost = match super::act_costs::beside_hours(view, choice.choice) {
        Some(uses) => format!("{cost}. {uses}"),
        None => cost,
    };
    let routine = match choice.routine {
        RoutineEffect::ReplacesOnce => "Our neighborhood work waits this once",
        RoutineEffect::RemainsPaused => "Neighborhood work stays paused",
        RoutineEffect::Continues => "This is our neighborhood work",
        RoutineEffect::Pauses => "Pauses neighborhood work",
        RoutineEffect::Resumes => "Resumes neighborhood work",
    };
    let benefit = benefit_text(view, choice);
    let resolution = choice.resolves_period.map_or_else(
        || "Not known".into(),
        |period| format!("When period {period} closes"),
    );
    format!(
        "Cost: {cost}\nWho: {parties}\nDone: {resolution}\nRoutine: {routine}\nWhat it may bring: {benefit}"
    )
}

/// What the members' hours may bring where the order sends them.
const fn members_hours(to: OrganizerMemberHours) -> &'static str {
    match to {
        OrganizerMemberHours::Doors => {
            "The households they reach at doors know the programme when the county counts."
        }
        OrganizerMemberHours::Workplaces => {
            "They talk with the people they work beside, and invite whoever is ready to join."
        }
        OrganizerMemberHours::CommonLand => {
            "They save soil and grow food for neighbors who go without."
        }
        OrganizerMemberHours::Care => {
            "Whoever gets all the care they were short of has proof of us, and can join us."
        }
        OrganizerMemberHours::Strike(_) => {
            "They talk with the strikers there, and invite whoever hasn't joined."
        }
    }
}

/// What the act may bring about, as the card's outcome line states it.
fn benefit_text(view: &OrganizerView, choice: &PracticeChoice) -> String {
    use babylon_persistence::runtime_session::OrganizerAllocation;
    match choice.benefit {
        PossibleBenefit::Report {
            observed_period: Some(period),
        } => format!("What they saw in period {period}, if they take part."),
        PossibleBenefit::Report {
            observed_period: None,
        } => "Nothing to report until a period closes.".into(),
        PossibleBenefit::WorkplaceContact => {
            "They may go on sharing reports with us, if they take part.".into()
        }
        PossibleBenefit::NeighborhoodContact => "We stay in touch with them, if they take part.".into(),
        PossibleBenefit::Collection => choice.collection.map_or_else(
            || "We don't know yet what they could give.".into(),
            |row| {
                format!(
                    "Up to {}, once their own needs are met.",
                    crate::human_numbers::money(match choice.allocation {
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
        PossibleBenefit::MembersHours(to) => members_hours(to).into(),
        PossibleBenefit::Bill(votes) => votes.map_or_else(
            || "The commission votes on it next period.".into(),
            super::government_words::our_bill_on_the_card,
        ),
        PossibleBenefit::Prison => {
            "People held organize on the hours we bring, and what families stand behind counts when a rising ends.".into()
        }
        PossibleBenefit::WorkplaceInvestigation => {
            "What a call there would cost the employer and the strikers becomes known to us.".into()
        }
        PossibleBenefit::CountyContact => {
            let joins = "The households there ready to act with us are invited; those that join make it a place to call.";
            super::act_costs::without_a_demand(view, choice.choice)
                .map_or_else(|| joins.into(), |lacks| format!("{joins} {lacks}"))
        }
        PossibleBenefit::TenantCommittee => {
            "More homes in the tenants' committee; a strike there withholds more rent.".into()
        }
        PossibleBenefit::OwnersCommittee => {
            "More homes in the owners' committee; their people come when we stand at the doors.".into()
        }
        PossibleBenefit::DoorsHeld => {
            "Where we outnumber the officers, a household keeps its home for now.".into()
        }
        PossibleBenefit::TakenIn => {
            "Fewer households sleep outside or in shelters, and they know who took them in.".into()
        }
        PossibleBenefit::RentStrike => {
            "A landlord that cannot pay its lender without this rent gives way and cuts it.".into()
        }
        PossibleBenefit::RentStrikeEnd => {
            "The strike ends; the rent put aside goes to the landlord.".into()
        }
        PossibleBenefit::Doctrine => {
            "We hold it from next period, and it takes its hours each period after."
                .into()
        }
        PossibleBenefit::DoctrineStudy => DOCTRINE_STUDY_BENEFIT.into(),
        PossibleBenefit::DoctrineNotOpen => {
            "Nothing: this line is not open yet, so we spend nothing on it.".into()
        }
        PossibleBenefit::Agitation => format!(
            "{}. It rises here and next door, and fades each period. A ready workplace can back a strike call.",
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
            "Readiness: neighborhood {} of {cap} · {workplace}",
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
        choice.target.map(|target| format!("At: {}", target.label)),
        choice
            .partner
            .map(|partner| format!("With: {}", partner.label)),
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
    /// Tells one thing that happened, in a paragraph of its own.
    fn tell(&mut self, news: &str) {
        self.copy.push_str(news);
        self.copy.push_str("\n\n");
    }

    /// Tells each thing that happened, in a paragraph of its own.
    fn tell_all(&mut self, news: &[String]) {
        for news in news {
            self.tell(news);
        }
    }

    fn link(&mut self, session: &ObserverSession, period: u64, caption: String, dest: Destination) {
        let link = (caption, DatedLink::new(session, period, dest));
        if !self.links.contains(&link) {
            self.links.push(link);
        }
    }

    fn encounters(&mut self, session: &ObserverSession, period: u64, rows: &DispatchRows) {
        for row in &rows.encounters {
            self.tell(&format!(
                "CITY PD VISIT. A public venue check-in puts City PD at {}. Whether one of us was there, and what they know, is not known to us.",
                row.subject.label
            ));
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
                self.tell(&presentation::food_stands(row.support.status));
            }
            self.link(
                session,
                period,
                "What came of it".into(),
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
            // One sentence, dated where it is of an earlier period. The button under the news opens the report
            // itself, with its figures and where it comes from.
            let mut news = presentation::report_news(row.source.label, &observation.report);
            if observation.observed_period != period {
                let _ = write!(news, " (Period {})", observation.observed_period);
            }
            self.tell(&news);
            self.link(
                session,
                period,
                format!(
                    "{} · {}",
                    presentation::report_topic(&observation.report),
                    row.source.label
                ),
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
        "Food is in transit from P{}. {window} Coordination on arrival can compete with routine hours. Open Our routine to review Pause.",
        pending.dispatch_period
    ))
}

/// Who joined us, who left us, who became cadre and who went off the job or back to it at this period's meeting, with the way to the list of our people.
fn tell_members(scope: &Scope, live: Option<&OrganizerView>, period: u64, bulletin: &mut Bulletin) {
    let told = live.and_then(|view| {
        let notice = view.meeting.as_ref()?;
        let place = |workplace| super::organize_sites::workplace_name(view, workplace);
        Some([
            super::membership::joined_news(notice, period, place),
            super::membership::left_news(
                notice,
                |workplace| super::strike_sites::contract_ended(view, workplace),
                place,
            ),
            super::cadre::news(notice, period),
            super::cadre::job_news(notice),
        ])
    });
    let mut news: Vec<String> = told.into_iter().flatten().flatten().collect();
    if let (Some(view), Some(done)) = (live, super::meeting_news::done(&scope.client, period)) {
        news.extend(super::meeting_news::news(done, view));
    }
    if news.is_empty() {
        return;
    }
    for told in &news {
        bulletin.tell(told);
    }
    bulletin.link(
        &scope.session,
        period,
        "See our people".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Meeting)),
    );
}

/// The region that broke away this period, with the way to what its loss does at home.
fn tell_abroad(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = super::abroad::page_at(&scope.client, period);
    let Some(news) = page.and_then(super::abroad::news) else {
        return;
    };
    bulletin.tell(&news);
    bulletin.link(
        &scope.session,
        period,
        "Read what the loss does here".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Abroad)),
    );
}

/// The uprisings that began, stand or ended this period, with the way to what our members can do.
fn tell_prisons(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let notice = scope
        .client
        .view
        .as_ref()
        .and_then(|view| view.prison_work.as_ref());
    let page = super::prisons::page_at(&scope.client, period);
    let news = page
        .map(|page| super::prisons::news(page, notice))
        .unwrap_or_default();
    if news.is_empty() {
        return;
    }
    for told in &news {
        bulletin.tell(told);
    }
    bulletin.link(
        &scope.session,
        period,
        "Send our members' hours there".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Prisons)),
    );
}

/// The news beside the county's own: the regions abroad, the jails and prisons, the land, and the nations.
fn tell_places(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    tell_abroad(scope, period, bulletin);
    tell_prisons(scope, period, bulletin);
    tell_land(scope, period, bulletin);
    tell_nations(scope, period, bulletin);
}

/// Once a year, what farming has done to the soil, with the way to the places it wore most.
fn tell_land(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = super::land::page_at(&scope.client, period);
    let Some(news) = page.and_then(super::land::news) else {
        return;
    };
    bulletin.tell(&news);
    bulletin.link(
        &scope.session,
        period,
        "Read what the land has left".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Land)),
    );
}

/// How the commission voted on our bill this period, with the way to each seat's vote.
fn tell_county(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = scope.client.government.as_ref();
    let Some(news) = page
        .filter(|page| page.period == period)
        .and_then(super::government_words::vote_news)
    else {
        return;
    };
    bulletin.tell(&news);
    bulletin.link(
        &scope.session,
        period,
        "See how each seat voted".into(),
        Destination::Detail(DispatchDestination::Inspector(
            OrganizerInspector::CountyVote,
        )),
    );
}

/// The live contract names both the deadline and the board that can answer it.
fn tell_bargaining(scope: &Scope, bulletin: &mut Bulletin) {
    let Some(view) = super::strike_fund::live_view(&scope.client, &scope.session) else {
        return;
    };
    for contract in &view.won_contracts {
        if view.period.checked_add(1) != Some(contract.bargaining_opens()) {
            continue;
        }
        bulletin.tell(&super::strike_sites::bargaining_news(view, contract));
        let (title, board) = if super::strike_sites::bargaining_contact(view, contract).is_some() {
            (
                super::organize_sites::TITLE,
                OrganizerInspector::OrganizeSites,
            )
        } else if view.strike.is_some() {
            (super::strike_sites::TITLE, OrganizerInspector::StrikeSites)
        } else {
            continue;
        };
        bulletin.link(
            &scope.session,
            view.period,
            title.into(),
            Destination::Detail(DispatchDestination::Inspector(board)),
        );
    }
}
/// The settler program as it becomes law or ends, with the way to its record.
fn tell_nations(scope: &Scope, period: u64, bulletin: &mut Bulletin) {
    let page = super::nations::page_at(&scope.client, period);
    let Some(news) = page.and_then(super::nations::news) else {
        return;
    };
    bulletin.tell(&news);
    bulletin.link(
        &scope.session,
        period,
        "Read who it takes from".into(),
        Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Nations)),
    );
}

/// What the militia did and what it comes for next, with the way to meet it.
fn tell_militia(scope: &Scope, live: Option<&OrganizerView>, period: u64, bulletin: &mut Bulletin) {
    bulletin.tell_all(&live.map(super::militia::news).unwrap_or_default());
    if live.and_then(super::militia::coming).is_some() {
        bulletin.link(
            &scope.session,
            period,
            super::contact::TITLE.into(),
            Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Contact)),
        );
    }
}

/// What the homes' notice adds to the period's news, with the way to the tenants.
fn tell_homes(scope: &Scope, homes: &HomesNews, period: u64, bulletin: &mut Bulletin) {
    for news in homes.evictions.iter().chain(&homes.foreclosures) {
        bulletin.tell(news);
    }
    if homes.any() {
        bulletin.link(
            &scope.session,
            period,
            super::tenants::TITLE.into(),
            Destination::Detail(DispatchDestination::Inspector(OrganizerInspector::Tenants)),
        );
    }
}

/// How our standing call goes, by the two amounts the rule weighs.
fn tell_standing_call(scope: &Scope, live: Option<&OrganizerView>, bulletin: &mut Bulletin) {
    let news =
        live.and_then(|view| super::strike_sites::standing_news(view, &scope.client.standing_asks));
    if let Some(news) = news {
        bulletin.tell(&news);
    }
}

pub(super) fn bulletin(scope: &Scope, report: Option<&Dispatch>) -> Bulletin {
    let Some(dispatch) = workspace::dispatch(&scope.client, scope.session.viewed_tick) else {
        return Bulletin {
            heading: "Period dispatch".into(),
            copy: "Reading the news…".into(),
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
    let lead = report.and_then(|report| report.brief(&scope.session, &scope.client));
    if let Some((story, _)) = &lead {
        bulletin.tell(story);
    }
    tell_militia(scope, live, dispatch.period, &mut bulletin);
    bulletin.tell_all(&live.map(super::strike_sites::won_news).unwrap_or_default());
    tell_bargaining(scope, &mut bulletin);
    if let Some(news) = live.and_then(super::strike_fund::paid_news) {
        bulletin.tell(&news);
    }
    tell_county(scope, dispatch.period, &mut bulletin);
    tell_members(scope, live, dispatch.period, &mut bulletin);
    let homes = live.map(super::tenants::news).unwrap_or_default();
    bulletin.tell_all(&homes.strikes);
    let pay_cuts = live.map(super::pay_cuts::news).unwrap_or_default();
    bulletin.tell_all(&pay_cuts.ours);
    tell_places(scope, dispatch.period, &mut bulletin);
    bulletin.tell(&presentation::dispatch_practices(&dispatch));
    tell_standing_call(scope, live, &mut bulletin);
    bulletin.tell_all(&pay_cuts.others);
    tell_homes(scope, &homes, dispatch.period, &mut bulletin);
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
        bulletin.tell(&support);
    }
    if let Some(warning) = arrival_warning(&scope.client, dispatch.period) {
        bulletin.tell(&warning);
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
    if lead.is_some()
        || !dispatch.history.practices.is_empty()
        || !dispatch.history.reports.is_empty()
        || !dispatch.history.encounters.is_empty()
    {
        bulletin.link(
            &scope.session,
            dispatch.period,
            lead.map_or("Dated history", |(_, label)| label).into(),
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
        "The plan is being set. Wait a moment."
    } else if client.commitment.is_some() {
        "The plan for this period is set. Advance, or take it back."
    } else if matches!(action, OrganizerAction::Choose(OrganizerChoice::Collect))
        || client.choice() == OrganizerChoice::Collect
    {
        if client
            .collection_preview()
            .is_some_and(|terms| terms.cash_consent == OrganizerGiftConsent::Refuse)
        {
            "They've said they won't give money. Other work we do with them doesn't change that."
        } else {
            "We don't know yet what they could give. Try again in a moment."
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
