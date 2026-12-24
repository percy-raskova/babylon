//! Text projections over granted organizer records, never material ledger truth.
use babylon_kernel::currency::Currency;
use babylon_persistence::runtime_session::OrganizerAidFoodPreview;

use babylon_persistence::runtime_session::OrganizerAllocation;
use babylon_persistence::runtime_session::OrganizerBodyDisclosure;
use babylon_persistence::runtime_session::{
    OrganizerAidFunding, OrganizerAidOption, OrganizerChoice, OrganizerCollectionOutcome,
    OrganizerCollectionResolution, OrganizerCommitment, OrganizerGiftConsent, OrganizerInquiry,
    OrganizerMaterialAidPreview, OrganizerObservation, OrganizerOutcome, OrganizerPartnerFacts,
    OrganizerPartnerResponse, OrganizerPauseReason, OrganizerPreview, OrganizerRefusal,
    OrganizerReport, OrganizerView,
};
use babylon_practice_contract::OrganizerStrikeTerms;
use std::fmt::Write as _;

use super::evidence::EvidenceMode;
use super::workspace::{DispatchPractice, PeriodDispatch};
use super::{OrganizerClient, OrganizerInspector};
use crate::class_graph::read::ClassGraphReading;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;

const REINFORCE_PURPOSE: &str = "Purpose: Try to contact the workplace partner for future report sharing. This is not household aid.";
const REINFORCE_CONSEQUENCE: &str = "If contact is completed, it can renew a report-sharing agreement later; it does not itself provide a report.";

pub(super) fn choice(value: OrganizerChoice) -> &'static str {
    match value {
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost) => "Ask about work and output",
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived) => "Ask about maintenance",
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(_)) => {
            "Investigate a workplace of the county"
        }
        OrganizerChoice::Reinforce => "Reinforce workplace contact",
        OrganizerChoice::OrganizeAt { .. } => "Organize at a workplace of the county",
        super::workspace::AGITATE_AT_WORKPLACE => "Agitate at the workplace",
        super::workspace::AGITATE_IN_NEIGHBOURHOOD => "Agitate in the neighbourhood",
        OrganizerChoice::Agitate { .. } => "Agitate nearby",
        OrganizerChoice::Engage(_) => "Meet the State in the street",
        OrganizerChoice::Collect => "Collect a voluntary contribution",
        OrganizerChoice::LocalAid => "Organize local aid",
        OrganizerChoice::RemoteAid => "Organize remote solidarity",
        OrganizerChoice::InviteToHearing(offer) => super::hearing::label(offer),
        OrganizerChoice::ReviewContact(_) => "County review contact",
        OrganizerChoice::Hold => "Keep current routine",
        OrganizerChoice::PauseStanding => "Pause neighborhood work",
        OrganizerChoice::ResumeStanding => "Resume neighborhood work",
        // The calls the workspace offers state their ask in their names, at the national step of pay.
        OrganizerChoice::CallStrike { asked_steps: 1, .. } => "Call a stoppage · ask 2.5%",
        OrganizerChoice::CallStrike { asked_steps: 4, .. } => "Call a stoppage · ask 10%",
        OrganizerChoice::CallStrike { asked_steps: 8, .. } => "Call a stoppage · ask 20%",
        OrganizerChoice::CallStrike { .. } => "Call a stoppage",
        OrganizerChoice::WithdrawStrike => "Withdraw the call",
        OrganizerChoice::MeetTenants { .. } => "Meet a landlord's tenants",
        OrganizerChoice::MeetOwners { .. } => "Meet owners behind on their loans",
        OrganizerChoice::StandAtDoors { .. } => "Stand at the doors",
        OrganizerChoice::TakeIn => "Take in people without a home",
        OrganizerChoice::CallRentStrike { .. } => "Call a rent strike",
        OrganizerChoice::EndRentStrike { .. } => "End the rent strike",
        OrganizerChoice::DeclareDoctrine { .. } => super::doctrine::label(value),
        OrganizerChoice::DeclareCampaign { .. } => "Declare a campaign",
        OrganizerChoice::FileCandidacy { .. } => "File for a seat",
        OrganizerChoice::Canvass { .. } => "Canvass the neighbourhood",
        OrganizerChoice::SendMembers { .. } => "Send the members' hours",
        OrganizerChoice::MoveBill { .. } => "Move a bill",
    }
}

/// The verb and 3x3 cell a choice files into, as the player-facing grammar names them (ADR341):
/// "Investigate · Manage resources / Other actors". A standing-work control files nowhere.
pub(super) fn practice_line(value: OrganizerChoice) -> Option<String> {
    let (practice, cell) = babylon_practice_contract::organizer_choice_practice(value)?;
    Some(format!(
        "{} · {} / {}",
        practice.label(),
        cell.row_label()?,
        cell.column_label()?
    ))
}

/// A choice's name on a page that reads the campaign: an act of agitation at one of the campaign's two
/// hexes is named by its place (PER-56).
pub(super) fn choice_in(view: Option<&OrganizerView>, value: OrganizerChoice) -> &'static str {
    choice(view.map_or(value, |view| super::workspace::placed(view, value)))
}

/// A choice's name in a sentence that has room for the place: an act at one workplace of the county names it.
pub(super) fn choice_at(view: Option<&OrganizerView>, value: OrganizerChoice) -> String {
    if let (Some(view), OrganizerChoice::CallStrike { workplace, .. }) = (view, value) {
        let place = super::strike_sites::workplace_name(view, workplace);
        return format!("{} at {place}", choice_in(Some(view), value));
    }
    if let (Some(view), Some(act)) = (view, babylon_practice_contract::tenant_act(value)) {
        let name = super::tenants::landlord_name(view, act.landlord);
        return match value {
            OrganizerChoice::MeetTenants { .. } => format!("Meet the tenants of {name}"),
            _ => format!("{} at {name}", choice_in(Some(view), value)),
        };
    }
    let place = view.zip(babylon_practice_contract::county_act_workplace(value));
    let Some((view, workplace)) = place else {
        return choice_in(view, value).into();
    };
    let act = match value {
        OrganizerChoice::OrganizeAt { .. } => "Organize",
        _ => "Investigate",
    };
    let name = super::organize_sites::workplace_name(view, workplace);
    format!("{act} at {name}")
}

/// Whether an act is at our own workplace, with its committee: an act at one workplace of the county names that
/// one, and our organizer does it alone.
fn with_the_committee(choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::Inquiry(_) | OrganizerChoice::Reinforce
    ) && babylon_practice_contract::county_act_workplace(choice).is_none()
}

/// What an act costs of the organizer's hours: a line draws on the hours that the lines we hold leave free, and
/// every other act on the hours we promised to work outside, which the head of the screen shows too.
pub(super) fn cost(choice: OrganizerChoice, hours: u64, available: u64) -> String {
    let kind = if matches!(choice, OrganizerChoice::DeclareDoctrine { .. }) {
        "free"
    } else {
        "promised"
    };
    format!(
        "{} of our {} {kind} organizer-hours",
        crate::observer_ui::grouped(hours),
        crate::observer_ui::grouped(available)
    )
}

/// A choice's heading: its verb and cell over the specific act, or the act alone for a
/// standing-work control.
pub(super) fn heading(value: OrganizerChoice) -> String {
    practice_line(value).map_or_else(
        || choice(value).into(),
        |line| format!("{line}\n{}", choice(value)),
    )
}

/// Intended work only; actual receipts use factual choice and outcome paths.
pub(super) fn flavor(view: &OrganizerView, choice: OrganizerChoice) -> &'static str {
    match choice {
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost) => {
            "Put the workplace's account of work and output on the table."
        }
        OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived) => {
            "Ask what kept the work going, and what went unrepaired."
        }
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(_)) => {
            "Find out who works there and what a stoppage there would cost the employer and the strikers."
        }
        OrganizerChoice::Reinforce => "Keep a line open to the people at work.",
        OrganizerChoice::OrganizeAt { .. } => {
            "Talk with the people who work there; the households ready to act with us are invited to join."
        }
        OrganizerChoice::Agitate { .. } => {
            "Talk it up on the street; readiness rises here and next door, and fades if left alone."
        }
        OrganizerChoice::Engage(_) => {
            "Fight a duel at the street with the cards we have loaded; the State plays its own, at recorded odds."
        }
        OrganizerChoice::DeclareDoctrine { .. } => {
            "Take up a line, or study it over periods. It changes what we can do, and takes hours each period."
        }
        OrganizerChoice::DeclareCampaign { .. } => {
            "Declare a campaign for the county's Commission and the bills we pledge."
        }
        OrganizerChoice::FileCandidacy { .. } => {
            "Name a member for a seat; the county clerk takes the $100 fee from our account."
        }
        OrganizerChoice::Canvass { .. } => {
            "Knock on the neighbourhood's doors; the readiness agitation left there reaches more."
        }
        OrganizerChoice::SendMembers { .. } => {
            "Send the members' contact hours to doors in our district, or back to their workplaces."
        }
        OrganizerChoice::MoveBill { .. } => "Move a bill from our seat for the body's vote.",
        OrganizerChoice::Collect => "Pass the hat; household needs and consent come first.",
        OrganizerChoice::LocalAid => "Put food toward a nearby household's needs.",
        OrganizerChoice::RemoteAid => {
            "Send support across the distance; the route still has to carry it."
        }
        OrganizerChoice::InviteToHearing(offer) => super::hearing::terms(offer),
        OrganizerChoice::ReviewContact(_) => {
            "Reach out to one household in a named position before the county's next review."
        }
        OrganizerChoice::Hold if view.standing.authorized => {
            "Keep showing up for the neighborhood contact work."
        }
        OrganizerChoice::Hold => "Leave the pause in place for another period.",
        OrganizerChoice::PauseStanding => "Call a pause in the neighborhood contact work.",
        OrganizerChoice::ResumeStanding => "Put the neighborhood contact work back on the agenda.",
        OrganizerChoice::CallStrike { .. } => {
            "Put a stoppage to everyone who works there; each household decides whether to stop."
        }
        OrganizerChoice::WithdrawStrike => "Take the call back; whoever stopped goes back to work.",
        OrganizerChoice::MeetTenants { .. } => {
            "Sit down with the tenants of one landlord; twelve homes or so join their committee."
        }
        OrganizerChoice::MeetOwners { .. } => {
            "Sit down with owners who may lose their homes; twelve homes or so join their committee."
        }
        OrganizerChoice::StandAtDoors { .. } => {
            "Go with the members to the homes the court's officers come to; outnumbered, they leave."
        }
        OrganizerChoice::TakeIn => {
            "Members give a room to households that sleep outside or in a shelter, until they find a home."
        }
        OrganizerChoice::CallRentStrike { .. } => {
            "The committee stops paying rent together until the landlord gives way or the court rules."
        }
        OrganizerChoice::EndRentStrike { .. } => {
            "The committee pays again, and the rent it put aside goes to the landlord."
        }
    }
}

pub(super) fn refusal(value: OrganizerRefusal) -> &'static str {
    match value {
        OrganizerRefusal::WrongCampaign => {
            "Another game was opened. Look over the plan again."
        }
        OrganizerRefusal::WrongAuthority => "This is not ours to decide.",
        OrganizerRefusal::StalePeriod => {
            "A period has passed. Look over the plan again."
        }
        OrganizerRefusal::ContentChanged | OrganizerRefusal::ResourceContractChanged => {
            "The rules of this game changed. Open it again, then look over the plan."
        }
        OrganizerRefusal::InsufficientCommittedTime => {
            "We do not have the hours for this."
        }
        OrganizerRefusal::CollectionUnavailable => {
            "No captured collection mandate is offered here."
        }
        OrganizerRefusal::CollectionCashRefused => {
            "The household has declined this cash contribution."
        }
        OrganizerRefusal::HearingUnavailable => "No invitation can be issued for the next period.",
        OrganizerRefusal::ReviewUnavailable => {
            "No county review session follows the next period."
        }
        OrganizerRefusal::AidUnavailable => "No captured aid mandate is offered here.",
        OrganizerRefusal::AidReceivingRefused => {
            "The recipient has not consented to receive this gift."
        }
        OrganizerRefusal::PendingAidConflict => "The earlier commitment to this partner is still open, including its freight. A new cash-only proposal also waits for closure.",
        OrganizerRefusal::HouseholdTimeAlreadySpent => {
            "Those household hours were already committed to a resolved period."
        }
        OrganizerRefusal::StandingWorkPaused => "Our routine is already paused.",
        OrganizerRefusal::StandingWorkAlreadyActive => "Our routine is already running.",
        OrganizerRefusal::InvalidCommand => {
            "We cannot do this in this game."
        }
        OrganizerRefusal::StrikeUnavailable => {
            "This campaign does not weigh the pay fight; no call can be made."
        }
        OrganizerRefusal::StrikeAlreadyCalled => {
            "A call already stands at the workplace; one demand at a time."
        }
        OrganizerRefusal::StrikeWorkplaceWithoutMembers => {
            "No member works there: a call goes only where we have members."
        }
        OrganizerRefusal::NoStrikeCalled => "No call stands to withdraw.",
        OrganizerRefusal::TenantsUnavailable
        | OrganizerRefusal::NotACountyLandlord
        | OrganizerRefusal::NobodyBehind
        | OrganizerRefusal::NoDoorsToHold
        | OrganizerRefusal::NobodyToTakeIn
        | OrganizerRefusal::NoOrganizedTenants
        | OrganizerRefusal::RentStrikeStands
        | OrganizerRefusal::NoRentStrike => super::tenants::refusal_words(value),
        OrganizerRefusal::StrikeUnderContract => {
            "Our contract covers that workplace: no call there until its last period has passed."
        }
        OrganizerRefusal::OrganizeAtUnavailable => {
            "This campaign keeps no workplaces of the county besides our own; there is nowhere else to organize."
        }
        OrganizerRefusal::NotACountyWorkplace => {
            "That is not a workplace of our county where we may organize."
        }
        OrganizerRefusal::AgitationUnavailable => {
            "No agitation here: this campaign has no streets to agitate."
        }
        OrganizerRefusal::EngagementUnavailable => {
            "No engagement: the hand no longer matches what the organization holds, or there is no street to fight at."
        }
        OrganizerRefusal::ReadinessShort => {
            "Not ready: the workplace needs more agitation before this call."
        }
        OrganizerRefusal::DoctrineUnavailable => {
            "This game has no doctrine to take up."
        }
        OrganizerRefusal::DoctrineAlreadyHeld => "We already hold this line.",
        OrganizerRefusal::DoctrineNotOpen => {
            "This line is not open yet: it changes nothing in the game so far."
        }
        OrganizerRefusal::DoctrineRequirementMissing => {
            "We have to take up the one before it first."
        }
        OrganizerRefusal::DoctrineExcluded => "A line we hold shuts this one out.",
        OrganizerRefusal::DoctrineFundsShort => {
            "This line costs money, and we have no account of our own to pay it from."
        }
        OrganizerRefusal::DoctrineLineMissing => {
            "Shut until we take up a line that opens it. Doctrine and the State shows which."
        }
        OrganizerRefusal::CampaignUnavailable
        | OrganizerRefusal::NoCampaign
        | OrganizerRefusal::CampaignStanding
        | OrganizerRefusal::PastFilingPeriod
        | OrganizerRefusal::PetitionShort
        | OrganizerRefusal::FilingFeeUncovered
        | OrganizerRefusal::NoMemberToName
        | OrganizerRefusal::CandidacyStands
        | OrganizerRefusal::NoSeat => election_refusal(value),
    }
}

/// Why an act of the election or of our seat cannot be ordered.
const fn election_refusal(value: OrganizerRefusal) -> &'static str {
    match value {
        OrganizerRefusal::CampaignUnavailable => {
            "No election is left to run in: the county holds none in this campaign."
        }
        OrganizerRefusal::NoCampaign => "We have declared no campaign that stands.",
        OrganizerRefusal::CampaignStanding => "Our campaign stands until its count.",
        OrganizerRefusal::PastFilingPeriod => "Filing for this election has closed.",
        OrganizerRefusal::PetitionShort => {
            "Our petition is short: we have reached too few households of the district."
        }
        OrganizerRefusal::FilingFeeUncovered => {
            "We have no account of our own to pay the filing fee from."
        }
        OrganizerRefusal::NoMemberToName => "No member of ours to name for this.",
        OrganizerRefusal::CandidacyStands => "We already stand a candidate for this seat.",
        OrganizerRefusal::NoSeat => "We hold no seat to move a bill from.",
        _ => "This ruling is unavailable under the current action contract.",
    }
}

pub(super) fn partner(view: &OrganizerView, actor: u64) -> &str {
    if actor == view.workplace_partner_id {
        &view.workplace_partner_label
    } else if actor == view.neighborhood_partner_id {
        &view.neighborhood_partner_label
    } else if actor == view.actor_id {
        &view.organization_label
    } else if let Some(option) = view
        .aid_partners
        .iter()
        .find(|option| option.actor_id == actor)
    {
        &option.label
    } else {
        "An attributed participant"
    }
}

pub(super) fn report(value: &OrganizerReport) -> String {
    match value {
        OrganizerReport::Partner { facts, .. } => super::partner_copy::detail(facts),
        OrganizerReport::ReducedWork { previous_labor_hours, performed_labor_hours } => format!(
            "Less work was performed: {} labor-hours, compared with {} in the previous period.", crate::observer_ui::grouped(*performed_labor_hours), crate::observer_ui::grouped(*previous_labor_hours)
        ),
        OrganizerReport::Work { performed_labor_hours, output_kg, previous_labor_hours, previous_output_kg } => {
            let mut text = format!("Work performed: {} labor-hours. Output: {} kg.", crate::observer_ui::grouped(*performed_labor_hours), crate::observer_ui::grouped(*output_kg));
            if let Some(hours) = previous_labor_hours { let _ = write!(text, " Previous work: {} labor-hours.", crate::observer_ui::grouped(*hours)); }
            if let Some(output) = previous_output_kg { let _ = write!(text, " Previous output: {} kg.", crate::observer_ui::grouped(*output)); } else { text.push_str(" Earlier output was not reported."); }
            text
        },
        OrganizerReport::Maintenance { enabled_batches, consumed_batches, expired_batches } => format!(
            "Maintenance service received: {} enabled batches; {} used; {} expired. These are consumer records, not the provider's private accounts.", crate::observer_ui::grouped(*enabled_batches), crate::observer_ui::grouped(*consumed_batches), crate::observer_ui::grouped(*expired_batches)
        ),
    }
}

/// What a report comes to, in one plain sentence that names who sent it. [`report`] holds its figures.
pub(super) fn report_news(source: &str, value: &OrganizerReport) -> String {
    let grouped = crate::observer_ui::grouped;
    let news = match value {
        OrganizerReport::Partner { facts, .. } => super::partner_copy::plain(facts),
        OrganizerReport::ReducedWork {
            previous_labor_hours,
            performed_labor_hours,
        } => format!(
            "work fell to {} labor-hours from {}.",
            grouped(*performed_labor_hours),
            grouped(*previous_labor_hours)
        ),
        OrganizerReport::Work {
            performed_labor_hours,
            output_kg,
            ..
        } => format!(
            "{} labor-hours of work made {} kg.",
            grouped(*performed_labor_hours),
            grouped(*output_kg)
        ),
        OrganizerReport::Maintenance {
            enabled_batches,
            consumed_batches,
            ..
        } => format!(
            "{} of the {} batches of maintenance received were used.",
            grouped(*consumed_batches),
            grouped(*enabled_batches)
        ),
    };
    format!("{source}: {news}")
}

pub(super) fn report_kind(value: &OrganizerReport) -> &'static str {
    match value {
        OrganizerReport::Partner { facts, .. } => facts.title(),
        OrganizerReport::Work { .. } => "Work and output",
        OrganizerReport::ReducedWork { .. } => "Reduced work",
        OrganizerReport::Maintenance { .. } => "Maintenance received",
    }
}

/// What a report is about, in one or two words, for a button that also names who sent it.
pub(super) const fn report_topic(value: &OrganizerReport) -> &'static str {
    use OrganizerPartnerFacts::{
        EssentialServices, FoodProvision, OpeningAssessment, ParticipationTime,
    };
    match value {
        OrganizerReport::Partner { facts, .. } => match facts {
            OpeningAssessment { .. } | FoodProvision { .. } => "Food",
            EssentialServices { .. } => "Services",
            ParticipationTime { .. } => "Their time",
        },
        OrganizerReport::Work { .. } | OrganizerReport::ReducedWork { .. } => "Work",
        OrganizerReport::Maintenance { .. } => "Maintenance",
    }
}

pub(super) fn report_origin(item: &OrganizerObservation) -> &'static str {
    if matches!(item.report, OrganizerReport::Partner { .. }) {
        "Shared partner report · derived from captured material evidence"
    } else if item.receipt_id.is_some() {
        "Requested inquiry"
    } else if item.observed_period == 0 && item.acquired_period == 0 {
        "Captured initial report · period 0"
    } else {
        "Automatic report"
    }
}

pub(super) fn report_caption(item: &OrganizerObservation) -> String {
    format!(
        "{} · observed P{}, received P{} · {}",
        match &item.report {
            OrganizerReport::Partner { facts, .. } => super::partner_copy::headline(facts),
            other => report_kind(other).to_owned(),
        },
        item.observed_period,
        item.acquired_period,
        report_origin(item)
    )
}

pub(super) fn observation(
    view: &OrganizerView,
    item: &OrganizerObservation,
    current_period: u64,
) -> String {
    let mut text = format!(
        "{}\n\nSource: {}\nObserved period {} · Received period {}\n{}\nSubject: {}",
        report(&item.report),
        partner(view, item.source_actor_id),
        item.observed_period,
        item.acquired_period,
        report_origin(item),
        if matches!(item.report, OrganizerReport::Partner { .. }) {
            partner(view, item.subject_id)
        } else {
            &view.workplace_label
        },
    );
    if let OrganizerReport::Partner { facts, .. } = &item.report {
        let prior = super::partner_copy::prior(view, item, current_period, facts);
        if let Some((r, previous)) = prior {
            let _ = write!(
                text,
                "\nEarlier shared report P{}. {}",
                r.observed_period,
                super::partner_copy::detail(previous)
            );
        } else {
            text.push_str("\nEarlier comparable report unknown.");
        }
        text.push_str("\nShared topics cover the named requirements only. Other purchases and the uses of any particular gift remain unknown.");
    }
    if item.observed_period < current_period {
        text.push_str("\nHISTORICAL REPORT · These facts describe the earlier observed period.");
    }
    if item.receipt_id.is_some() {
        text.push_str("\nReceived through your inquiry. Acquiring this report did not cause its work or output.");
    }
    text
}

pub(super) fn situation(view: &OrganizerView, subject_id: u64, period: u64) -> String {
    let latest = view
        .observations
        .iter()
        .filter(|item| {
            item.actor_id == view.actor_id
                && item.subject_id == subject_id
                && view.knows_report_subject(item)
                && item.acquired_period <= period
                && item.observed_period <= period
        })
        .max_by_key(|item| (item.observed_period, item.acquired_period));
    latest.map_or_else(
        || {
            if subject_id != view.workplace_id {
                format!("{} · No report from this partner is available at period {period}.",partner(view,subject_id))
            } else if period == 0 {
                "No period has closed yet, so there is nothing for them to report. Asking now still costs the hours.".into()
            } else if period != view.period {
                "Open Cited workplace Archive to review earned reports at the inspected period.".into()
            } else if view.total_observation_count > 0 {
                "The recent snapshot includes no workplace report for this inspected period. Open Cited workplace Archive to review earned older reports.".into()
            } else {
                "No workplace report obtained at this period. An inquiry requests a report; participation and evidence are not guaranteed.".into()
            }
        },
        |item| {
            let age = if item.observed_period == 0 && item.acquired_period == 0 {
                "opening report"
            } else if item.observed_period < period {
                "historical report"
            } else {
                "latest completed period"
            };
            let source = if item.receipt_id.is_some() {
                "inquiry"
            } else if item.observed_period == 0 && item.acquired_period == 0 {
                "captured opening report"
            } else {
                "automatic report"
            };
            format!(
                "{}\nObserved period {} · {age}\n{} · {source} · acquired period {}",
                report(&item.report),
                item.observed_period,
                partner(view, item.source_actor_id),
                item.acquired_period,
            )
        },
    )
}

/// The visits our organizers make while no plan takes their place, and whether they stand.
pub(super) fn context(view: &OrganizerView) -> String {
    let group = partner(view, view.standing.partner_actor_id);
    if view.standing.authorized {
        return format!(
            "Each period we visit {group}, for {}. A plan we confirm takes the place of the visit for that period. They decide for themselves whether to take part.",
            organizer_hours(view.contact_hours)
        );
    }
    match view.standing.paused_reason {
        Some(OrganizerPauseReason::Explicit) => {
            format!("Our visits to {group} are paused, because we stopped them.")
        }
        Some(OrganizerPauseReason::InsufficientCommittedTime) => format!(
            "Our visits to {group} are paused: they take {}, and we have {} a period.",
            organizer_hours(view.contact_hours),
            crate::observer_ui::grouped(view.available_hours)
        ),
        Some(OrganizerPauseReason::InsufficientAvailableTime) => {
            format!("Our visits to {group} are paused: the households have no time to give.")
        }
        None => format!("We haven't started visiting {group}."),
    }
}

fn organizer_hours(hours: u64) -> String {
    let unit = if hours == 1 {
        "organizer-hour"
    } else {
        "organizer-hours"
    };
    format!("{} {unit}", crate::observer_ui::grouped(hours))
}

/// Who gives our hours, how many of them `period` used, and what they want and object to.
fn whose_hours(view: &OrganizerView, period: u64) -> String {
    let mut text = String::new();
    for position in &view.positions {
        let used: u64 = view
            .receipts
            .iter()
            .filter(|receipt| receipt.period == period)
            .flat_map(|receipt| &receipt.time_use)
            .filter(|time| time.contributor_id == position.contributor_id)
            .map(|time| time.hours)
            .sum();
        let _ = write!(
            text,
            "{}\nGives {} a period. Period {period} used {}.",
            position.label,
            organizer_hours(position.promised_hours),
            crate::observer_ui::grouped(used)
        );
        for (name, words) in [
            ("They want", &position.concern),
            ("They object", &position.objection),
            ("We talk about it again", &position.review_condition),
        ] {
            if !words.is_empty() {
                let _ = write!(text, "\n{name}: {words}");
            }
        }
        text.push_str("\n\n");
    }
    text.push_str("An objection doesn't stop us, because the last word is yours. Nobody gives more hours than they promised.");
    text
}

/// The hours an act of agitation at `site` costs and the readiness standing there (PER-56). A campaign
/// without agitation terms states neither.
fn agitation(view: &OrganizerView, site: u64, hours: &str) -> String {
    let Some(notice) = view.agitation else {
        return "This campaign has no agitation terms".into();
    };
    let cap = babylon_practice_contract::AGITATION_READINESS_CAP;
    let workplace = format!(
        "Readiness at the workplace: {} of {cap} · a call put now may ask up to {} steps of pay",
        notice.workplace_readiness, notice.workplace_readiness_after_fade
    );
    let place = if site == notice.workplace_cell {
        workplace
    } else if site == notice.neighbourhood_cell {
        format!(
            "Readiness in the neighbourhood: {} of {cap}\n{workplace}",
            notice.neighbourhood_readiness
        )
    } else {
        format!("Next door to our own workplace\n{workplace}")
    };
    format!("{hours} organizer-hours\n{place}")
}

fn practice_hours(view: &OrganizerView, choice: OrganizerChoice) -> u64 {
    match choice {
        OrganizerChoice::Inquiry(_) => view.inquiry_hours,
        OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::ResumeStanding
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::CallStrike { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::MoveBill { .. } => view.contact_hours,
        OrganizerChoice::Hold if view.standing.authorized => view.contact_hours,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            let kind = if choice == OrganizerChoice::LocalAid {
                babylon_persistence::runtime_session::OrganizerAidKind::Local
            } else {
                babylon_persistence::runtime_session::OrganizerAidKind::Remote
            };
            view.aid_options
                .iter()
                .find(|option| option.kind == kind)
                .map_or(0, |option| option.coordination_hours)
        }
        OrganizerChoice::Agitate { .. } | OrganizerChoice::Engage(_) => {
            view.agitation.map_or(0, |notice| notice.agitation_hours)
        }
        OrganizerChoice::DeclareDoctrine { .. } => {
            super::doctrine::declaration_hours(view, choice).unwrap_or(0)
        }
        // Authenticated collection hours are carried by the snapshot.
        OrganizerChoice::Collect
        | OrganizerChoice::Hold
        | OrganizerChoice::PauseStanding
        | OrganizerChoice::WithdrawStrike
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::SendMembers { .. } => 0,
        OrganizerChoice::InviteToHearing(_) => {
            super::hearing::invitation(view).map_or(0, |hearing| hearing.attendance_hours)
        }
    }
}

pub(super) fn client_approach(
    client: &OrganizerClient,
    view: &OrganizerView,
    choice: OrganizerChoice,
) -> String {
    format!(
        "{}\n{}",
        flavor(view, choice),
        approach_terms(client, view, choice)
    )
}

/// What a call asks as a share of the rate: its steps at the national step of pay, in percent.
pub(super) fn asked_percent(asked_steps: u16) -> String {
    let basis_points = i128::from(asked_steps) * babylon_material_circuit::NATIONAL_PAY_STEP_BPS;
    let (whole, hundredths) = (basis_points / 100, basis_points % 100);
    if hundredths == 0 {
        return format!("{whole}%");
    }
    let hundredths = format!("{hundredths:02}");
    format!("{whole}.{}%", hundredths.trim_end_matches('0'))
}

/// What a call asks, on its card: the share of the rate, its steps and, for a call at our own workplace where
/// the world discloses what the organization's own households are paid there, the money it is to them a period.
/// A step is counted as the weighings count it (ADR323 PF10). A call elsewhere (`workplace`) asks on the rates
/// there, which the forecast of that workplace shows (ADR349 R5).
fn asked(
    view: &OrganizerView,
    asked_steps: u16,
    workplace: Option<OrganizerStrikeTerms>,
) -> String {
    let steps = if asked_steps == 1 { "step" } else { "steps" };
    let share = format!(
        "Asked: {} above the rate ({asked_steps} {steps} of pay)",
        asked_percent(asked_steps)
    );
    let pay = view.strike.and_then(|notice| notice.pay);
    let more = pay.filter(|_| workplace.is_none()).and_then(|pay| {
        let rate = Currency::from_micro_units(i128::from(pay.rate_micros_per_hour));
        babylon_material_circuit::national_pay_step(rate)
            .ok()?
            .micro_units()
            .checked_mul(i128::from(asked_steps))?
            .checked_mul(i128::from(pay.member_hours))
    });
    let share = match more {
        Some(micros) => format!(
            "{share} · {} more a period for your own households",
            crate::human_numbers::money(micros)
        ),
        None => share,
    };
    format!("{share}{}", asked_readiness(view, asked_steps))
}

/// The readiness a call needs against what the workplace will hold (PER-56): a unit for each step it asks,
/// counted as the next fade leaves it. Nothing where the campaign has no agitation terms, which asks no
/// readiness of a call.
fn asked_readiness(view: &OrganizerView, asked_steps: u16) -> String {
    let Some(notice) = view.agitation else {
        return String::new();
    };
    let (needs, holds) = (
        u32::from(asked_steps),
        notice.workplace_readiness_after_fade,
    );
    let short = if holds < needs {
        format!(
            " · short by {}. Agitate here first, or ask for less.",
            needs - holds
        )
    } else {
        String::new()
    };
    format!(
        "\nNeeds {needs} readiness at the site · the site holds {holds} after the next fade{short}"
    )
}

/// The strike fund on the strike's own cards (ADR323 PF3): the organization's money as the period opens, what it
/// does for a call and, where the world discloses it, the pay a period out costs the organization's own
/// households. Nothing where the organization's account is not read.
fn strike_fund(client: &OrganizerClient, view: &OrganizerView, choice: OrganizerChoice) -> String {
    let Some(terms) = client.collection_preview() else {
        return String::new();
    };
    let fund = crate::human_numbers::money(terms.organization_cash_micros);
    let pays = if terms.organization_cash_micros <= 0 {
        "nobody is paid to stop"
    } else if choice == OrganizerChoice::WithdrawStrike {
        "strike pay goes each period to your own households who are out"
    } else {
        "pays your own households the pay they give up while it lasts"
    };
    let given_up = view
        .strike
        .and_then(|notice| notice.pay)
        .and_then(|pay| {
            i128::from(pay.rate_micros_per_hour).checked_mul(i128::from(pay.member_hours))
        })
        .map_or_else(String::new, |micros| {
            format!(
                " · they give up {} a period out",
                crate::human_numbers::money(micros)
            )
        });
    format!("\nStrike fund: {fund} · {pays}{given_up}")
}

fn approach_terms(
    client: &OrganizerClient,
    view: &OrganizerView,
    choice: OrganizerChoice,
) -> String {
    if choice == OrganizerChoice::Collect {
        return collection_detail(client, view);
    }
    if matches!(
        choice,
        OrganizerChoice::CallStrike { .. } | OrganizerChoice::WithdrawStrike
    ) {
        return format!(
            "{}{}",
            approach(view, choice),
            strike_fund(client, view, choice)
        );
    }
    if !matches!(
        choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    ) {
        return approach(view, choice);
    }
    let Some(preview) = client.aid_preview(choice) else {
        return "No authenticated current material terms. Refresh before choosing aid.".into();
    };
    if let Some(pending) = client
        .pending_aid
        .iter()
        .find(|pending| {
            pending.kind == preview.kind
                && pending.mandate_id == preview.mandate_id
                && pending.admitted_period <= view.period
        })
        .filter(|_| {
            view.period == preview.period
                && preview.receiving_consent == OrganizerGiftConsent::Accept
                && !view
                    .aid_options
                    .iter()
                    .any(|option| option.kind == preview.kind)
        })
    {
        let kind = match pending.kind {
            babylon_persistence::runtime_session::OrganizerAidKind::Local => "local aid",
            babylon_persistence::runtime_session::OrganizerAidKind::Remote => "remote solidarity",
        };
        let progress = if view.period < pending.dispatch_period {
            "Accepted support awaits its scheduled dispatch; no delivery is credited."
        } else if pending.kind == babylon_persistence::runtime_session::OrganizerAidKind::Remote {
            "Accepted support remains in transit; arrival is not yet credited."
        } else {
            "Accepted support remains pending. Read its actual result in Practice history."
        };
        let response=pending.response.as_ref().map_or_else(||"Later coordination still needs independent authorization.".to_owned(),|r|format!("Partner response in P{}: {}. Later food will not consume more coordination hours.",r.period,response(r.partner_response)));
        return format!("PENDING SUPPORT · {kind}\nOriginal admission: period {}; dispatch: period {}.\n{progress}\nOpen Practice history to follow this commitment's dispatch, arrival or terminal failure.\nAnother {kind} ruling remains unavailable while this support is pending. {response}", pending.admitted_period, pending.dispatch_period);
    }
    let recipient = aid_recipient(view, preview);
    let mut text = recipient.map_or_else(
        || "UNAVAILABLE · Recipient attribution unavailable. Refresh before choosing aid.\n".into(),
        |option| {
            format!(
                "Recipient: {}\n{}\n",
                option.partner_label,
                super::partner_copy::aid_food_report(view, preview)
            )
        },
    );
    let _ = writeln!(text, "Material preview: period {}.", preview.period);
    if let Some(period) = preview.period.checked_add(1) {
        let _ = writeln!(text, "Scheduled material resolution: period {period}.");
    } else {
        text.push_str("Scheduled material resolution unavailable. Refresh before choosing aid.\n");
    }
    let food_consent = match preview.receiving_consent {
        OrganizerGiftConsent::Accept => "accepted",
        OrganizerGiftConsent::Refuse => "refused",
    };
    let cash_consent = match preview.cash_receiving_consent {
        OrganizerGiftConsent::Accept => "accepted",
        OrganizerGiftConsent::Refuse => "refused",
    };
    if recipient.is_some() {
        let _ = writeln!(text, "Current recipient receiving consent: food {food_consent}; cash {cash_consent}; later practice needs a separate agreement.");
    } else {
        let _ = writeln!(text, "Current receiving consent is unverified; preview recorded food {food_consent}; cash {cash_consent}. Refresh before choosing aid.");
    }
    text.push_str(&aid_terms(preview));
    text.push_str(if view.standing.authorized {
        " Our neighborhood work waits this once."
    } else {
        " Our neighborhood routine stays paused."
    });
    text
}

pub(super) fn aid_recipient<'a>(
    view: &'a OrganizerView,
    preview: &OrganizerMaterialAidPreview,
) -> Option<&'a OrganizerAidOption> {
    let mut options = view
        .aid_options
        .iter()
        .filter(|option| option.kind == preview.kind);
    options.next().filter(|option| {
        options.next().is_none()
            && view.period == preview.period
            && option.partner_actor_id == preview.recipient_actor_id
            && option.receiving_consent == preview.receiving_consent
            && !option.partner_label.trim().is_empty()
    })
}

pub(super) fn aid_terms_attributed(client: &OrganizerClient, choice: OrganizerChoice) -> bool {
    client
        .view
        .as_ref()
        .zip(client.aid_preview(choice))
        .is_some_and(|(view, terms)| aid_recipient(view, terms).is_some())
}

fn aid_review_terms(client: &OrganizerClient, choice: OrganizerChoice) -> String {
    let Some(view) = &client.view else {
        return "UNAVAILABLE · Current material terms are unavailable. Refresh before choosing aid.".into();
    };
    let Some(terms) = client.aid_preview(choice) else {
        return "UNAVAILABLE · Current material terms are unavailable. Refresh before choosing aid.".into();
    };
    let Some(recipient) = aid_recipient(view, terms) else {
        return "UNAVAILABLE · Recipient attribution unavailable. Refresh before choosing aid."
            .into();
    };
    let consent = match terms.receiving_consent {
        OrganizerGiftConsent::Accept => "accepted",
        OrganizerGiftConsent::Refuse => "refused for food",
    };
    let food = terms.food.as_ref().map_or_else(
        || "Food delivery is unavailable.".into(),
        |food| format!("Food mandate ceiling: up to {} food units ({} grams each); protected surplus: {} units. Actual fulfillment may be lower.\nFulfillment: {} household hours per dispatched unit.", crate::observer_ui::grouped(terms.maximum_quantity), crate::observer_ui::grouped(food.grams_per_unit), crate::observer_ui::grouped(food.donor_stock.saturating_sub(food.own_need)), crate::observer_ui::grouped(food.fulfillment_hours_per_unit)),
    );
    format!(
        "Recipient: {}\n{food}\nIndependent cash cap: {}. {}.\nReceiving consent: {consent}.",
        recipient.partner_label,
        crate::human_numbers::money(terms.maximum_cash_micros),
        aid_cash_text(terms.funding)
    )
}

fn selected_aid(
    client: &OrganizerClient,
    allocation: OrganizerAllocation,
    choice: OrganizerChoice,
    resolves: u64,
) -> String {
    let OrganizerAllocation::Aid {
        food_quantity,
        cash_micros,
    } = allocation
    else {
        return "Selected allocation unavailable.".into();
    };
    let terms = client.aid_preview(choice);
    let hours = terms
        .and_then(|t| t.food.as_ref())
        .and_then(|food| food.fulfillment_hours_per_unit.checked_mul(food_quantity));
    let next = resolves.checked_add(1).map_or_else(
        || "outside the campaign clock".to_owned(),
        |p| format!("P{p}"),
    );
    format!("Selected: {food_quantity} food parcels and {}. Up to {} donor household hours if all selected parcels dispatch. Cash receiving: {}. At P{resolves} cash can settle after ordinary orders. The next ordinary purchase opportunity is {next}; purchases and prices are uncertain. Food travels separately. First positive cash or actually consumed food permits one independent response.",crate::human_numbers::money(cash_micros),hours.map_or_else(||"unknown".into(),|h|h.to_string()),terms.map_or("unknown",|t|match t.cash_receiving_consent{OrganizerGiftConsent::Accept=>"accepted",OrganizerGiftConsent::Refuse=>"refused"}))
}

fn aid_cash_text(funding: OrganizerAidFunding) -> String {
    match funding {
        OrganizerAidFunding::Unavailable => "Cash funding unavailable".into(),
        OrganizerAidFunding::Mandated => {
            "Cash gift authorized. The payer balance is private".into()
        }
        OrganizerAidFunding::Organization { cash_micros } => format!(
            "Organization cash: {}",
            crate::human_numbers::money(cash_micros)
        ),
    }
}

fn collection_review_terms(client: &OrganizerClient) -> String {
    let Some(terms) = client.collection_preview() else {
        return "UNAVAILABLE · Current collection terms are unavailable. Refresh before choosing collection.".into();
    };
    let consent = match terms.cash_consent {
        OrganizerGiftConsent::Accept => "accepted independently",
        OrganizerGiftConsent::Refuse => "refused independently",
    };
    format!("Contributor: {}\nVoluntary gift: up to {}; {} shared material hours. Cash consent: {consent}.\nProtected cash floor: {}. Protected consumption, closing stocks and due payments come first. If a fully funded essential need remains unmet, the household keeps its refund. An unmet service without full funding blocks the gift. A partial gift still costs the fixed hours. Organization cash: {}. No cash or time is reserved.", terms.contributor_label, crate::human_numbers::money(terms.maximum_cash_micros), crate::observer_ui::grouped(terms.collection_hours), crate::human_numbers::money(terms.protected_cash_floor_micros), crate::human_numbers::money(terms.organization_cash_micros))
}

fn aid_terms(preview: &OrganizerMaterialAidPreview) -> String {
    let mut text = format!(
        "{}. Independent cash cap: {}, separate from food.\n",
        aid_cash_text(preview.funding),
        crate::human_numbers::money(preview.maximum_cash_micros)
    );
    if let Some(food) = &preview.food {
        let surplus = food.donor_stock.saturating_sub(food.own_need);
        let _ = writeln!(text, "Donor household pantry: {} units; own food need: {}; protected surplus: {}.\nCaptured food maximum: {} food units ({} grams per unit); actual fulfillment may be lower.\nFulfillment: {} household hours per dispatched unit; later coordination: {} hours. These compete with other work.", crate::observer_ui::grouped(food.donor_stock), crate::observer_ui::grouped(food.own_need), crate::observer_ui::grouped(surplus), crate::observer_ui::grouped(preview.maximum_quantity), crate::observer_ui::grouped(food.grams_per_unit), crate::observer_ui::grouped(food.fulfillment_hours_per_unit), crate::observer_ui::grouped(preview.coordination_hours));
        append_aid_constraints(&mut text, food);
    } else {
        text.push_str("Food delivery is unavailable.\n");
    }
    text.push_str("Preview only: no cash, food, freight or time is reserved. Later ordinary work has first call on time. Settled cash or bounded consumed-food credit may permit a separate independently authorized practice; no agreement is guaranteed.");
    text
}

fn append_aid_constraints(text: &mut String, food: &OrganizerAidFoodPreview) {
    use babylon_persistence::runtime_session::OrganizerAidTransportPreview;
    if let Some(offer) = &food.ordinary_offer {
        let _ = writeln!(
            text,
            "Ordinary quoted food price: {} per unit; this gift is not a purchase at that price.",
            crate::human_numbers::money(offer.unit_price)
        );
    } else {
        text.push_str("No ordinary food quote is available for comparison.\n");
    }
    match &food.time {
        Some(time) => {
            let _ = writeln!(text, "Last closed period {}: {} household hours remain. This is observed past supply, not next-period reserved time.", time.period, crate::observer_ui::grouped(time.remaining_hours));
        }
        None => text.push_str(
            "No closed household time receipt yet; available future hours are unknown.\n",
        ),
    }
    match &food.transport {
        OrganizerAidTransportPreview::Local => text.push_str("Local food can reach the pantry in its dispatch period; the donor's own food needs and available household hours still constrain fulfillment.\n"),
        OrganizerAidTransportPreview::Routed { stages, .. } => {
            let earliest = stages.last().and_then(|stage| stage.departure_period.checked_add(u64::from(stage.travel_periods)));
            if let Some(period) = earliest { let _ = writeln!(text, "Earliest possible arrival: period {period}; not a delivery guarantee."); }
            else { text.push_str("Earliest arrival is unavailable; no arrival guarantee.\n"); }
            for stage in stages {
                let _ = writeln!(text, "Route stage {}: {} periods; loss {} per million; departure preview period {}.", stage.stage_index, stage.travel_periods, stage.loss_ppm, stage.departure_period);
                for capacity in &stage.capacities {
                    match capacity.remaining_grams {
                        Some(grams) => { let _ = writeln!(text, "Shared corridor remaining capacity: {} grams; commercial freight competes for it.", crate::observer_ui::grouped(grams)); }
                        None => text.push_str("Shared corridor capacity at future departure is unknown.\n"),
                    }
                }
            }
        }
    }
}

fn aid_history(client: &OrganizerClient, period: u64) -> String {
    use babylon_persistence::runtime_session::OrganizerFoodDelivery;
    let mut text = String::from("\nAID SUPPORT · separate from workplace observations\n");
    for pending in &client.pending_aid {
        if client
            .view
            .as_ref()
            .is_some_and(|view| view.period == period)
            && pending.admitted_period <= period
        {
            let label = match pending.kind {
                babylon_persistence::runtime_session::OrganizerAidKind::Local => "local aid",
                babylon_persistence::runtime_session::OrganizerAidKind::Remote => {
                    "remote solidarity"
                }
            };
            if period < pending.dispatch_period {
                let _ = writeln!(text, "Pending {label}: original admission {}. Scheduled dispatch: period {}; no delivery is credited.", pending.admitted_period, pending.dispatch_period);
            } else {
                let coordination = pending.response.as_ref().map_or_else(
                    || "Independent response awaits qualifying support.".to_owned(),
                    |r| {
                        format!(
                            "Partner response in P{}: {}. No repeat on arrival.",
                            r.period,
                            response(r.partner_response)
                        )
                    },
                );
                let _=writeln!(text,"Pending {label}: original admission {}; dispatch {}. Surviving delivery awaits actual arrival. {coordination}",pending.admitted_period,pending.dispatch_period);
            }
        }
    }
    for row in client
        .aid_resolutions
        .iter()
        .filter(|row| row.practice.period <= period && row.support.period <= period)
    {
        let _ = writeln!(
            text,
            "{:?}: original admission {}; dispatch {}; actual resolution {}.",
            row.pending.kind,
            row.pending.admitted_period,
            row.pending.dispatch_period,
            row.practice.period
        );
        match row.support.status {
            OrganizerFoodDelivery::NotRequested => text.push_str("No food selected.\n"),
            OrganizerFoodDelivery::AwaitingDelivery => {
                text.push_str("Surviving freight remains pending.\n");
            }
            OrganizerFoodDelivery::ReceivingRefused => {
                text.push_str("Food receiving was refused; cash settles independently.\n");
            }
            OrganizerFoodDelivery::TerminalFailure => {
                text.push_str("Terminal food failure; no food grant and no surviving delivery.\n");
            }
            OrganizerFoodDelivery::Granted { granted_quantity } => {
                let _ = writeln!(
                    text,
                    "Granted {} units.",
                    crate::observer_ui::grouped(granted_quantity)
                );
            }
        }
        let postings = &row.support.material_postings;
        let _ = writeln!(
            text,
            "Actual material postings in period {}: dispatched food {} units; donor household fulfillment {} hours.",
            row.support.period, crate::observer_ui::grouped(postings.dispatched_quantity), crate::observer_ui::grouped(postings.fulfillment_hours)
        );
        let _ = writeln!(
            text,
            "Freight loss in P{}: {} units.",
            row.support.period,
            crate::observer_ui::grouped(postings.lost_quantity)
        );
        let _ = writeln!(text, "{}", super::developments::dispatch_line(row));
        if let Some(first) = super::developments::response_line(row) {
            let _ = writeln!(text, "{first}");
        }
        if row.practice.outcome == OrganizerOutcome::AidResponseRetained {
            let _=writeln!(text,"P{} delivery update. The original response is final. Additional coordination: 0 hours.",row.support.period);
            continue;
        }
        let _ = writeln!(text, "Independent outcome: {}; partner {}; coordination {} hours. A declined practice never revokes a delivered gift.", outcome(row.practice.outcome), response(row.practice.partner_response), crate::observer_ui::grouped(row.practice.hours_spent));
    }
    text
}

pub(super) fn approach(view: &OrganizerView, choice: OrganizerChoice) -> String {
    let hours = crate::observer_ui::grouped(practice_hours(view, choice));
    let resolves = view
        .period
        .checked_add(1)
        .map_or_else(|| "unavailable".into(), |period| period.to_string());
    let displacement = if view.standing.authorized {
        "Our neighborhood work waits this once"
    } else {
        "Our neighborhood routine stays paused"
    };
    match choice {
        OrganizerChoice::InviteToHearing(offer) => format!("{}\n{displacement}\nHearing in period {resolves} · {hours} organizer-hours", super::hearing::terms(offer)),
        OrganizerChoice::ReviewContact(_) => format!("{hours} organizer-hours\n{displacement}\nHappens in period {resolves} · the county's session records who was reached"),
        OrganizerChoice::Collect => "Reading what they offer…".into(),
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid =>
            "A gift arriving and the aid work that follows are counted apart. Look over the plan to see what goes where.".into(),
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)) => format!("{hours} organizer-hours\nAt {} · our organizer alone\nWhat a call there would cost the employer and the strikers becomes known to us\n{displacement}\nHappens in period {resolves}", super::organize_sites::workplace_name(view, workplace)),
        OrganizerChoice::Inquiry(_) => {
            let report = if view.period == 0 {
                "No period has closed yet, so there is nothing for them to report".into()
            } else {
                format!("We ask for their report on period {}", view.period)
            };
            format!("{hours} organizer-hours\nAt {} · with {}\n{report}\n{displacement}\nHappens in period {resolves} · they decide whether to take part", view.workplace_label, view.workplace_partner_label)
        }
        OrganizerChoice::Reinforce => {
            let disclosure = if view.public_workplace_contact { "\nA meeting we hold there goes in the workplace desk's public record" } else { "" };
            format!("{hours} organizer-hours\nAt {} · with {}\n{REINFORCE_PURPOSE}\n{REINFORCE_CONSEQUENCE}{disclosure}\n{displacement}\nHappens in period {resolves} · they decide whether to take part", view.workplace_label, view.workplace_partner_label)
        },
        OrganizerChoice::OrganizeAt { workplace } => {
            let disclosure = if view.public_workplace_contact { "\nA meeting we hold there goes in the workplace desk's public record" } else { "" };
            format!("{hours} organizer-hours\nAt {} · the households paid there\nThose ready to act with us, as readiness stands at our workplace, are invited to join; once members work there, a call may be put there{disclosure}\n{displacement}\nHappens in period {resolves}", super::organize_sites::workplace_name(view, workplace))
        }
        OrganizerChoice::MeetTenants { landlord } => format!("{hours} organizer-hours\nWith the tenants of {} · our organizer alone\nHomes join the tenants' committee; with some in it, a rent strike may be called there\n{displacement}\nHappens in period {resolves}", super::tenants::landlord_name(view, landlord)),
        OrganizerChoice::MeetOwners { .. } => format!("{hours} organizer-hours\nWith owners who are behind on their loans · our organizer alone\nHomes join the owners' committee, and its people come when we stand at the doors\n{displacement}\nHappens in period {resolves}"),
        OrganizerChoice::StandAtDoors { at } => format!("{hours} organizer-hours, and the hours our members have for contacts\n{}\nEach home where we outnumber the officers stays with the people in it for now; they can be sent again\n{displacement}\nThe officers come in the period after {resolves}", super::owners::doors_terms(view, at)),
        OrganizerChoice::TakeIn => format!("{hours} organizer-hours, and the hours our members have for contacts\n{}\nThose outside come first; they stay until they find a home\n{displacement}\nThey move in in the period after {resolves}", super::without_homes::terms(view)),
        OrganizerChoice::CallRentStrike { landlord } => format!("{hours} organizer-hours\nAt {}\n{}\nThe rent is put aside, not lost; the strike stands until the landlord gives way, the court rules or we end it\n{displacement}\nHappens in period {resolves}", super::tenants::landlord_name(view, landlord), super::tenants::strike_terms(view, landlord)),
        OrganizerChoice::EndRentStrike { landlord } => format!("{hours} organizer-hours\nEnd the rent strike at {}\nThe rent put aside goes to the landlord\nHappens in period {resolves}", super::tenants::landlord_name(view, landlord)),
        OrganizerChoice::Agitate { site } => format!("{}\nReadiness rises there and next door, and fades each period\n{displacement}\nHappens in period {resolves}", agitation(view, site, &hours)),
        OrganizerChoice::Engage(engagement) => format!("{hours} organizer-hours\n{} · against City PD\n{}\n{displacement}\nHappens in period {resolves}", super::contact::site_name(view, engagement.site), super::contact::hand_line(&engagement)),
        OrganizerChoice::DeclareDoctrine { .. } => format!("{}{}\n{displacement}\nHappens in period {resolves}", super::doctrine::declaration_terms(choice), super::doctrine::study_terms(view, choice).map(|terms| format!("\n{terms}")).unwrap_or_default()),
        OrganizerChoice::DeclareCampaign { .. } | OrganizerChoice::FileCandidacy { .. } | OrganizerChoice::Canvass { .. } | OrganizerChoice::MoveBill { .. } => format!("{hours} organizer-hours\n{displacement}\nHappens in period {resolves}"),
        OrganizerChoice::SendMembers { .. } => format!("A standing order; no organizer-hours\nHappens in period {resolves}"),
        OrganizerChoice::Hold => {
            let routine = if view.standing.authorized {
                "Visit them as we do each period\nOur routine goes on"
            } else {
                "We make no visits\nOur routine stays paused"
            };
            format!("{hours} organizer-hours · neighborhood group\n{routine}\nHappens in period {resolves}")
        }
        OrganizerChoice::PauseStanding => format!("{hours} organizer-hours\nStop our neighborhood routine\nIt stays paused until we start it again\nHappens in period {resolves}"),
        OrganizerChoice::ResumeStanding => format!("{hours} organizer-hours · neighborhood group\nStart our routine again\nIt goes on from then\nHappens in period {resolves} · they decide whether to take part"),
        OrganizerChoice::CallStrike { asked_steps, workplace } => format!("{hours} organizer-hours\nAt {} · everyone who works there\n{}\nEach household decides whether to stop; the call stands until withdrawn or won\n{displacement}\nHappens in period {resolves}", super::strike_sites::workplace_name(view, workplace), asked(view, asked_steps, workplace)),
        OrganizerChoice::WithdrawStrike => format!("{hours} organizer-hours\nWithdraw the call at {}\nWhoever stopped goes back\nHappens in period {resolves}", super::strike_sites::workplace_name(view, view.strike.and_then(|notice| notice.call).and_then(|call| call.workplace))),
    }
}

/// What our practices of the period came to, as the period's news tells it: a line for each. The
/// receipts hold the parties and the amounts.
pub(super) fn dispatch_practices(dispatch: &PeriodDispatch) -> String {
    if dispatch.current.practices.is_empty() {
        let period = dispatch.period;
        return if period == 0 {
            "The game has just begun.".into()
        } else {
            format!("No receipt from this period is included in the recent window. Open Our practice Archive to review period {period}.")
        };
    }
    let mut rows: Vec<_> = dispatch.current.practices.iter().collect();
    // Identity sorts commitments, while typed outcomes order their stages.
    // Receipt IDs only break ties; they never select a supposedly latest result.
    rows.sort_by_key(|row| {
        let receipt = row.receipt;
        (
            receipt.actor_id,
            receipt.period,
            receipt.commitment_id.unwrap_or(receipt.receipt_id),
            choice(receipt.choice),
            aid_stage_order(receipt.outcome),
            receipt.receipt_id,
        )
    });
    let mut summaries = Vec::new();
    let mut index = 0;
    while let Some(first) = rows.get(index) {
        let mut end = index + 1;
        if first.receipt.commitment_id.is_some()
            && matches!(
                first.receipt.choice,
                OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
            )
        {
            while rows
                .get(end)
                .is_some_and(|next| same_aid_commitment(first, next))
            {
                end += 1;
            }
            summaries.push(aid_commitment_summary(&rows[index..end]));
        } else {
            summaries.push(practice_summary(first));
        }
        index = end;
    }
    summaries.join("\n\n")
}

fn same_aid_commitment(first: &DispatchPractice, next: &DispatchPractice) -> bool {
    first.receipt.actor_id == next.receipt.actor_id
        && first.receipt.period == next.receipt.period
        && first.receipt.choice == next.receipt.choice
        && first.receipt.commitment_id == next.receipt.commitment_id
}

fn aid_stage_order(outcome: OrganizerOutcome) -> u8 {
    match outcome {
        OrganizerOutcome::AidPracticeCompleted
        | OrganizerOutcome::AidPracticeUncompleted
        | OrganizerOutcome::InsufficientTime
        | OrganizerOutcome::AidResponseRetained => 0,
        OrganizerOutcome::NoQualifyingSupport => 1,
        OrganizerOutcome::AidAwaitingSupport => 2,
        OrganizerOutcome::AidScheduled => 3,
        OrganizerOutcome::EvidenceObtained
        | OrganizerOutcome::EvidenceWithheld
        | OrganizerOutcome::ContactCompleted
        | OrganizerOutcome::ContactUncompleted
        | OrganizerOutcome::CollectionCompleted
        | OrganizerOutcome::CollectionRefused
        | OrganizerOutcome::StandingPaused
        | OrganizerOutcome::StandingResumed
        | OrganizerOutcome::HearingInvitationIssued
        | OrganizerOutcome::ReviewContactMade
        | OrganizerOutcome::WorkplaceContactMade
        | OrganizerOutcome::WorkplaceInvestigated
        | OrganizerOutcome::StrikeCalled
        | OrganizerOutcome::StrikeWithdrawn
        | OrganizerOutcome::TenantsMet
        | OrganizerOutcome::OwnersMet
        | OrganizerOutcome::DoorsHeld
        | OrganizerOutcome::TakenIn
        | OrganizerOutcome::RentStrikeCalled
        | OrganizerOutcome::RentStrikeEnded
        | OrganizerOutcome::AgitationHeld
        | OrganizerOutcome::Engaged
        | OrganizerOutcome::DoctrineDeclared
        | OrganizerOutcome::DoctrineStudied
        | OrganizerOutcome::DoctrineNotDeclared
        | OrganizerOutcome::DoctrineFundsShort
        | OrganizerOutcome::CampaignDeclared
        | OrganizerOutcome::CandidacyFiled
        | OrganizerOutcome::FilingFeeShort
        | OrganizerOutcome::CanvassMade
        | OrganizerOutcome::MembersSent
        | OrganizerOutcome::BillMoved
        | OrganizerOutcome::NoAuthorizedPractice => 4,
    }
}

fn aid_commitment_summary(rows: &[&DispatchPractice]) -> String {
    let Some(first) = rows.first() else {
        return String::new();
    };
    let mut text = format!(
        "Period {} · accepted ruling\n{}",
        first.receipt.period,
        choice(first.receipt.choice)
    );
    for row in rows {
        let receipt = row.receipt;
        let stage = match receipt.outcome {
            OrganizerOutcome::AidScheduled => "Admission / scheduled support",
            OrganizerOutcome::AidAwaitingSupport => "Material delivery pending",
            OrganizerOutcome::AidResponseRetained => "Independent response retained",
            OrganizerOutcome::AidPracticeCompleted
            | OrganizerOutcome::AidPracticeUncompleted
            | OrganizerOutcome::InsufficientTime => "Independent response",
            OrganizerOutcome::NoQualifyingSupport => "Material resolution",
            OrganizerOutcome::EvidenceObtained
            | OrganizerOutcome::EvidenceWithheld
            | OrganizerOutcome::ContactCompleted
            | OrganizerOutcome::ContactUncompleted
            | OrganizerOutcome::CollectionCompleted
            | OrganizerOutcome::CollectionRefused
            | OrganizerOutcome::StandingPaused
            | OrganizerOutcome::StandingResumed
            | OrganizerOutcome::HearingInvitationIssued
            | OrganizerOutcome::ReviewContactMade
            | OrganizerOutcome::WorkplaceContactMade
            | OrganizerOutcome::WorkplaceInvestigated
            | OrganizerOutcome::StrikeCalled
            | OrganizerOutcome::StrikeWithdrawn
            | OrganizerOutcome::TenantsMet
            | OrganizerOutcome::OwnersMet
            | OrganizerOutcome::DoorsHeld
            | OrganizerOutcome::TakenIn
            | OrganizerOutcome::RentStrikeCalled
            | OrganizerOutcome::RentStrikeEnded
            | OrganizerOutcome::AgitationHeld
            | OrganizerOutcome::Engaged
            | OrganizerOutcome::DoctrineDeclared
            | OrganizerOutcome::DoctrineStudied
            | OrganizerOutcome::DoctrineNotDeclared
            | OrganizerOutcome::DoctrineFundsShort
            | OrganizerOutcome::CampaignDeclared
            | OrganizerOutcome::CandidacyFiled
            | OrganizerOutcome::FilingFeeShort
            | OrganizerOutcome::CanvassMade
            | OrganizerOutcome::MembersSent
            | OrganizerOutcome::BillMoved
            | OrganizerOutcome::NoAuthorizedPractice => "Resolution",
        };
        let _ = write!(text, "\n{stage} · {}", outcome(receipt.outcome));
        if matches!(
            receipt.outcome,
            OrganizerOutcome::AidPracticeCompleted
                | OrganizerOutcome::AidPracticeUncompleted
                | OrganizerOutcome::InsufficientTime
        ) {
            let participant = row
                .partner
                .map_or("Partner participation", |partner| partner.label);
            let _ = write!(
                text,
                "\n{} organizer-hours spent · {participant}: {}",
                receipt.hours_spent,
                response(receipt.partner_response)
            );
        }
        if let Some(resolution) = row.aid {
            if receipt.outcome == OrganizerOutcome::AidResponseRetained {
                if let Some(prior) = &resolution.pending.response {
                    let _ = write!(
                        text,
                        "\nRecorded P{}: {} · {} organizer-hours used then; no new coordination.",
                        prior.period,
                        response(prior.partner_response),
                        prior.hours_spent
                    );
                }
            }
            let material = super::developments::material_support(resolution, receipt.period);
            if !material.is_empty() {
                let _ = write!(text, "\nMaterial dispatch / delivery\n{material}");
            }
        }
    }
    text
}

/// What a practice came to.
fn practice_result(row: &DispatchPractice) -> String {
    let receipt = row.receipt;
    if receipt.contact_product_id.is_some() {
        "We met, and our agreement can renew next period".into()
    } else if receipt.observation_ids.is_empty() {
        outcome(receipt.outcome).into()
    } else {
        let count = receipt.observation_ids.len();
        let noun = if count == 1 { "report" } else { "reports" };
        format!("{} · {count} {noun} came in", outcome(receipt.outcome))
    }
}

fn practice_summary(row: &DispatchPractice) -> String {
    let receipt = row.receipt;
    if let Some((place, fight)) = row.fight {
        return super::contact::fight_news(place, fight);
    }
    // A routine that ran by itself is told apart from the same work ruled for this period.
    let did = if receipt.commitment_id.is_none() && receipt.standing_work {
        "Your routine ran"
    } else {
        row.did.as_str()
    };
    match receipt.choice {
        OrganizerChoice::InviteToHearing(_) => {
            return format!(
                "{did}: {}. Read Wayne hearing for attendance, authority and minutes.",
                outcome(receipt.outcome)
            )
        }
        OrganizerChoice::ReviewContact(_) => {
            return format!("{did}: {}", outcome(receipt.outcome));
        }
        OrganizerChoice::Collect => {
            return row.collection.map_or_else(
                || "Collection ruling resolved. Open Our practice Archive for the actual cash and shared-time result.".to_owned(),
                |row| format!("{did}: {}", collection_result(row)),
            )
        }
        _ => {}
    }
    let took_part = row.partner.map_or_else(String::new, |partner| {
        let answered = response(receipt.partner_response);
        let joined = match receipt.partner_response {
            OrganizerPartnerResponse::Participated | OrganizerPartnerResponse::Refused => " ",
            _ => ": ",
        };
        format!(" {}{joined}{answered}.", partner.label)
    });
    format!(
        "{did}: {} organizer-hours.{took_part} {}.",
        receipt.hours_spent,
        practice_result(row)
    )
}

/// Show only venue-log records earned by the controlled organizer by this period.
pub(super) fn encounter_history(
    client: &OrganizerClient,
    view: &OrganizerView,
    period: u64,
) -> String {
    let mut text = String::new();
    let Some(dispatch) = super::workspace::dispatch_for_view(client, view, period) else {
        return text;
    };
    for encounter in dispatch
        .history
        .encounters
        .iter()
        .chain(&dispatch.current.encounters)
    {
        let row = encounter.encounter;
        let _ = write!(
            text,
            "\n\nCITY PD VISIT · PERIOD {}\nA public venue check-in records City PD visiting {}. It does not establish whether our organizers were present or what City PD learned. Other activity remains unknown.\nOpen Cited workplace Archive for the source.",
            row.resolve_period, view.workplace_label
        );
    }
    text
}

fn resolving_review(client: &OrganizerClient) -> String {
    let period = client
        .commitment
        .as_ref()
        .map(|value| value.resolves_period)
        .or_else(|| client.view.as_ref()?.period.checked_add(1));
    let period = period.map_or_else(|| "pending".into(), |value| value.to_string());
    let practice = client.commitment.as_ref().map_or_else(
        || {
            if client
                .view
                .as_ref()
                .is_some_and(|view| view.standing.authorized)
            {
                "Our neighborhood routine is under way.".into()
            } else {
                "We have no routine this period.".into()
            }
        },
        |value| {
            format!(
                "{} · the plan is set.",
                choice_at(client.view.as_ref(), value.command.choice)
            )
        },
    );
    format!("PLAYING OUT · period {period}\n{practice}\nWe learn what came of it when the period closes.")
}

fn accepted_aid_review(client: &OrganizerClient, commitment: &OrganizerCommitment) -> String {
    let mut text = format!(
        "ACCEPTED · material resolution period {}\n{}",
        commitment.resolves_period,
        choice(commitment.command.choice)
    );
    let _ = write!(
        text,
        "\n{}",
        aid_review_terms(client, commitment.command.choice)
    );
    let _ = write!(
        text,
        "\n{}",
        selected_aid(
            client,
            commitment.command.allocation,
            commitment.command.choice,
            commitment.resolves_period
        )
    );
    if let Some(preview) = client.aid_preview(commitment.command.choice) {
        let _ = write!(
            text,
            "\nLater coordination: {} hours, if authorized.",
            crate::observer_ui::grouped(preview.coordination_hours)
        );
    }
    text.push_str("\nRuling fixed. Advance for material resolution. Coordination can follow positive cash or consumed food, subject to finite contributions and independent authorization; no coordination time is reserved.");
    text
}

fn accepted_collection_review(
    client: &OrganizerClient,
    commitment: &OrganizerCommitment,
) -> String {
    let terms = client.collection_preview().map_or_else(
        || "Captured original collection ruling".into(),
        |m| {
            format!(
                "{} · up to {} · {} shared material hours",
                m.contributor_label,
                crate::human_numbers::money(m.maximum_cash_micros),
                crate::observer_ui::grouped(m.collection_hours)
            )
        },
    );
    let routine = client
        .view
        .as_ref()
        .map_or("Neighborhood routine status unavailable.", |view| {
            if view.standing.authorized {
                "Our neighborhood work waits this once, whatever comes of it."
            } else {
                "Our neighborhood routine stays paused."
            }
        });
    let selected = match commitment.command.allocation {
        OrganizerAllocation::Collection { target_cash_micros } => {
            crate::human_numbers::money(target_cash_micros)
        }
        _ => "unavailable".into(),
    };
    format!("SET FOR PERIOD {}\nSelected contribution target {selected}.\n{terms}. Protected needs and fixed shared time are checked at close.\n{routine} Actual full, partial or refused payment appears after Advance. Later aid needs its own ruling.", commitment.resolves_period)
}

pub(super) fn review(
    client: &OrganizerClient,
    historical: bool,
    complete: bool,
    resolving: bool,
) -> String {
    if complete {
        return "CAMPAIGN COMPLETE\nInspect the retained reports and practice history, or start another campaign from Menu.".into();
    }
    if historical {
        return "HISTORICAL INSPECTION\nReturn Live to make a ruling. Your approach and notes remain in the draft.".into();
    }
    if resolving {
        return resolving_review(client);
    }
    if let Some(commitment) = &client.commitment {
        return accepted_review(client, commitment);
    }
    let Some(preview) = &client.preview else {
        let advance = client.view.as_ref().map_or_else(
            || "Waiting for the current organization before advancing.".into(),
            |view| if view.standing.authorized {
                format!("With no plan set, Advance runs our neighborhood routine, for {} organizer-hours.", view.contact_hours)
            } else {
                "Our routine is paused. With no plan set, we do nothing in the next period.".into()
            },
        );
        return format!(
            "{}\nLook over the plan, then confirm it. {advance}",
            choice_at(client.view.as_ref(), client.choice())
        );
    };
    preview_review(client, preview)
}

/// The closing report of a campaign that has run its final period (ADR341 D3): the period it
/// ended after, from the campaign's duration, the saved world and its hash, and the organization
/// as its last committed view shows it. It reads nothing the workspace does not already hold.
pub(super) fn closing_report(client: &OrganizerClient, session: &ObserverSession) -> String {
    let mut text = session
        .duration
        .and_then(babylon_kernel::clock::CampaignDuration::final_period)
        .map_or_else(
            || "CAMPAIGN COMPLETE\nNo later period runs.".to_owned(),
            |last| {
                let next = last.saturating_add(1);
                if session.keep_playing_offered() {
                    format!(
                        "CAMPAIGN COMPLETE · ENDED AFTER PERIOD {last}\nThe campaign ran its {last} periods, and the verdict is in. Period {next} runs only if you choose Keep playing."
                    )
                } else {
                    format!(
                        "CAMPAIGN COMPLETE · ENDED AFTER PERIOD {last}\nThe campaign ran its {last} periods. No period {next} runs."
                    )
                }
            },
        );
    let _ = write!(
        text,
        "\nThe world is saved: each completed period was saved as it closed.\nWorld hash: {}",
        session
            .world_hash
            .as_deref()
            .unwrap_or("unavailable in this observation")
    );
    match client
        .view
        .as_ref()
        .filter(|view| view.period == session.durable_tick)
    {
        Some(view) => {
            let _ = write!(
                text,
                "\n{} at period {}: {} organizer-hours committed for practice; {} agreement(s); {} practice receipts and {} reports retained.",
                view.organization_label,
                view.period,
                crate::observer_ui::grouped(view.available_hours),
                view.agreements.len(),
                view.total_receipt_count,
                view.total_observation_count
            );
        }
        None => text.push_str("\nThe organization's last reading is not loaded."),
    }
    text.push_str(
        "\nOpen the closing report to read what our work changed, or start another campaign from Menu.",
    );
    text
}

fn preview_review(client: &OrganizerClient, preview: &OrganizerPreview) -> String {
    let mut text = choice_at(client.view.as_ref(), preview.choice);
    if let OrganizerAllocation::Collection { target_cash_micros } = preview.allocation {
        let _ = write!(
            text,
            "\nSelected contribution target: {}.",
            crate::human_numbers::money(target_cash_micros)
        );
    }
    if let Some(view) = &client.view {
        let _ = write!(text, "\n{}", flavor(view, preview.choice));
    }
    if let Some(view) = client
        .view
        .as_ref()
        .filter(|_| with_the_committee(preview.choice))
    {
        let _ = write!(
            text,
            "\nAt {} · with {}",
            view.workplace_label, view.workplace_partner_label
        );
    }
    if preview.choice == OrganizerChoice::Reinforce {
        let _ = write!(text, "\n{REINFORCE_PURPOSE}");
    }
    match preview.choice {
        OrganizerChoice::InviteToHearing(_) => {
            if let Some((hearing, partner)) = client.view.as_ref().and_then(|view| {
                super::hearing::invitation(view).zip(super::hearing::invitee(view))
            }) {
                let _ = write!(
                    text,
                    "\nStanding claimant: {}\nInvite: {}\nHearing in period {} · next review in period {}\nCost to issue the invitation: {} of {} organizer-hours. Each attending group needs {} hours of its own time. Aid decisions remain with the ordinary accounts.",
                    hearing.claimant_label,
                    partner.label,
                    hearing.period,
                    hearing.review_period,
                    preview.required_hours,
                    preview.available_hours,
                    hearing.attendance_hours
                );
            }
        }
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            let _ = write!(
                text,
                "\n{}\n{}",
                selected_aid(
                    client,
                    preview.allocation,
                    preview.choice,
                    preview.resolves_period
                ),
                aid_review_terms(client, preview.choice)
            );
        }
        OrganizerChoice::Collect => {
            let _ = write!(text, "\n{}", collection_review_terms(client));
        }
        OrganizerChoice::ReviewContact(key) => {
            let _ = write!(
                text,
                "\n{}",
                super::county::contact_review(client, preview, key)
            );
        }
        _ => {
            let _ = write!(
                text,
                "\nCost: {}",
                cost(
                    preview.choice,
                    preview.required_hours,
                    preview.available_hours
                )
            );
        }
    }
    let _ = write!(text, "\n{}", preview_routine(preview));
    append_aid_later_terms(&mut text, client, preview.choice);
    if preview.choice == OrganizerChoice::Reinforce {
        let _ = write!(text, "\n{REINFORCE_CONSEQUENCE}");
        if client
            .view
            .as_ref()
            .is_some_and(|view| view.public_workplace_contact)
        {
            text.push_str("\nIf contact is completed, the workplace desk records it; Confirm alone creates no record.");
        }
    }
    append_preview_result(&mut text, client, preview);
    text
}

/// The aid review's later coordination terms and its preview-only line, for an aid choice.
fn append_aid_later_terms(text: &mut String, client: &OrganizerClient, choice: OrganizerChoice) {
    if matches!(
        choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    ) {
        if let Some(terms) = client.aid_preview(choice) {
            let _ = write!(text, "\nLater coordination: {} hours, conditional on positive cash or consumed food, finite contributions and separate independent authorization.", crate::observer_ui::grouped(terms.coordination_hours));
            text.push('\n');
            if let Some(food) = &terms.food {
                append_aid_constraints(text, food);
            }
        }
        text.push_str("\nPreview only: no cash, food, freight or time is reserved.");
    }
}

fn preview_routine(preview: &OrganizerPreview) -> &'static str {
    match preview.choice {
        OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
            if matches!(
                preview.refusal,
                Some(OrganizerRefusal::WrongCampaign | OrganizerRefusal::WrongAuthority)
            ) =>
        {
            "Routine effect is unavailable for this preview."
        }
        OrganizerChoice::Collect
        | OrganizerChoice::LocalAid
        | OrganizerChoice::RemoteAid
        | OrganizerChoice::Inquiry(_)
        | OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::InviteToHearing(_)
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::Agitate { .. }
        | OrganizerChoice::Engage(_)
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::MoveBill { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::CallStrike { .. }
            if preview.replaces_standing_work =>
        {
            "Our neighborhood work waits this once."
        }
        OrganizerChoice::Collect
        | OrganizerChoice::LocalAid
        | OrganizerChoice::RemoteAid
        | OrganizerChoice::Inquiry(_)
        | OrganizerChoice::Reinforce
        | OrganizerChoice::OrganizeAt { .. }
        | OrganizerChoice::InviteToHearing(_)
        | OrganizerChoice::ReviewContact(_)
        | OrganizerChoice::Agitate { .. }
        | OrganizerChoice::Engage(_)
        | OrganizerChoice::DeclareDoctrine { .. }
        | OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::MoveBill { .. }
        | OrganizerChoice::MeetTenants { .. }
        | OrganizerChoice::MeetOwners { .. }
        | OrganizerChoice::StandAtDoors { .. }
        | OrganizerChoice::TakeIn
        | OrganizerChoice::CallRentStrike { .. }
        | OrganizerChoice::CallStrike { .. } => "Our neighborhood routine stays paused.",
        OrganizerChoice::WithdrawStrike
        | OrganizerChoice::EndRentStrike { .. }
        | OrganizerChoice::SendMembers { .. } => "Our routine goes on as it is.",
        OrganizerChoice::PauseStanding => "Our routine stops until we start it again.",
        OrganizerChoice::ResumeStanding => "Our routine starts again now and goes on from then.",
        OrganizerChoice::Hold => "Our routine goes on as it is. If it is paused, it stays paused.",
    }
}

fn append_preview_result(text: &mut String, client: &OrganizerClient, preview: &OrganizerPreview) {
    if let Some(reason) = preview.refusal {
        let _ = write!(text, "\nUNAVAILABLE · {}", refusal(reason));
    } else {
        if matches!(preview.choice, OrganizerChoice::Inquiry(_)) {
            if preview.current_period == 0 {
                let _ = write!(text, "\nNo period has closed yet, so there is nothing for them to report. Asking now still spends {} organizer-hours.", crate::observer_ui::grouped(preview.required_hours));
            } else {
                let _ = write!(
                    text,
                    "\nWe ask for their report on period {}. They may not give one.",
                    preview.current_period
                );
            }
        }
        if preview.choice == OrganizerChoice::Collect {
            text.push_str(
                "\nReview reserves nothing; the actual collection or refusal follows Advance.",
            );
        } else if !matches!(
            preview.choice,
            OrganizerChoice::PauseStanding
                | OrganizerChoice::ReviewContact(_)
                | OrganizerChoice::Agitate { .. }
                | OrganizerChoice::DeclareDoctrine { .. }
                | OrganizerChoice::CallStrike { .. }
                | OrganizerChoice::MeetTenants { .. }
                | OrganizerChoice::MeetOwners { .. }
                | OrganizerChoice::StandAtDoors { .. }
                | OrganizerChoice::TakeIn
                | OrganizerChoice::CallRentStrike { .. }
                | OrganizerChoice::EndRentStrike { .. }
                | OrganizerChoice::WithdrawStrike
                | OrganizerChoice::Engage(_)
        ) {
            text.push_str("\nThey decide for themselves whether to take part.");
        }
    }
    let terms_unavailable = match preview.choice {
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid => {
            !aid_terms_attributed(client, preview.choice)
        }
        OrganizerChoice::Collect => client.collection_preview().is_none(),
        _ => false,
    };
    if preview.refusal.is_some() || terms_unavailable {
        let _ = write!(
            text,
            "\nProposed resolution: period {}. This choice cannot be confirmed as shown.",
            preview.resolves_period
        );
    } else {
        let resolution = if matches!(
            preview.choice,
            OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
        ) {
            "The goods are due to move in"
        } else {
            "It happens in"
        };
        let _ = write!(
            text,
            "\n{resolution} period {}. Confirm sets the plan, and Advance plays the period out.",
            preview.resolves_period
        );
    }
}

fn accepted_review(client: &OrganizerClient, commitment: &OrganizerCommitment) -> String {
    if matches!(
        commitment.command.choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    ) {
        return accepted_aid_review(client, commitment);
    }
    if commitment.command.choice == OrganizerChoice::Collect {
        return accepted_collection_review(client, commitment);
    }
    let mut text = format!(
        "SET FOR PERIOD {}\n{}",
        commitment.resolves_period,
        choice_at(client.view.as_ref(), commitment.command.choice)
    );
    if let Some(view) = &client.view {
        if with_the_committee(commitment.command.choice) {
            let _ = write!(
                text,
                "\nAt {} · with {}",
                view.workplace_label, view.workplace_partner_label
            );
        }
        let choice = commitment.command.choice;
        let hours = practice_hours(view, choice);
        // The view holds the hours promised to work outside, which a line doesn't draw on.
        let _ = if matches!(choice, OrganizerChoice::DeclareDoctrine { .. }) {
            write!(
                text,
                " · {} organizer-hours",
                crate::observer_ui::grouped(hours)
            )
        } else {
            write!(text, " · {}", cost(choice, hours, view.available_hours))
        };
    }
    if commitment.command.choice == OrganizerChoice::Reinforce {
        let _ = write!(text, "\n{REINFORCE_PURPOSE}\n{REINFORCE_CONSEQUENCE}");
    }
    text.push_str("\nThe plan is set. Advance, and it happens. The people we work with decide for themselves whether to take part.");
    text
}

pub(super) fn outcome(value: OrganizerOutcome) -> &'static str {
    match value {
        OrganizerOutcome::HearingInvitationIssued => "Invitation issued",
        OrganizerOutcome::ReviewContactMade => {
            "Reached out to one household for the county review."
        }
        OrganizerOutcome::CollectionCompleted => {
            "Voluntary contribution collected; funds available for later aid"
        }
        OrganizerOutcome::CollectionRefused => {
            "Collection refused; original ruling resolved without standing fallback"
        }
        OrganizerOutcome::EvidenceObtained => "We got a report",
        OrganizerOutcome::EvidenceWithheld => "We got no report",
        OrganizerOutcome::ContactCompleted => "We met",
        OrganizerOutcome::ContactUncompleted => "We did not reach them",
        OrganizerOutcome::AidScheduled => "Support committed; awaiting material resolution",
        OrganizerOutcome::AidAwaitingSupport => "Support remains in transit",
        OrganizerOutcome::NoQualifyingSupport => "Support did not qualify joint work",
        OrganizerOutcome::AidResponseRetained => "Earlier coordination response retained",
        OrganizerOutcome::AidPracticeCompleted => {
            "Mutual-aid practice completed; delivery has separate evidence"
        }
        OrganizerOutcome::AidPracticeUncompleted => {
            "Mutual-aid practice uncompleted; this does not revoke a delivered gift"
        }
        OrganizerOutcome::InsufficientTime => "We did not have the hours",
        OrganizerOutcome::StandingPaused => "Our routine is paused",
        OrganizerOutcome::StandingResumed => "Our routine is running again",
        OrganizerOutcome::StrikeCalled => {
            "Call put to everyone who works there; each household decides whether to stop"
        }
        OrganizerOutcome::StrikeWithdrawn => "Call withdrawn",
        OrganizerOutcome::TenantsMet => "The tenants met: homes join their committee next period",
        OrganizerOutcome::OwnersMet => "Owners met: homes join their committee next period",
        OrganizerOutcome::DoorsHeld => "We stand at the doors when the officers come",
        OrganizerOutcome::TakenIn => "Members make room: people without a home move in next period",
        OrganizerOutcome::RentStrikeCalled => {
            "Rent strike called: the committee withholds its rent from the next collection"
        }
        OrganizerOutcome::RentStrikeEnded => {
            "Rent strike ended: the rent put aside goes to the landlord"
        }
        OrganizerOutcome::WorkplaceContactMade => {
            "Contact made at the workplace; the households ready to act with us there are invited to join"
        }
        OrganizerOutcome::WorkplaceInvestigated => {
            "We know the workplace now: Where to organize lists it first, with what a call there would win"
        }
        OrganizerOutcome::AgitationHeld => "Agitation held: readiness rises here and next door",
        OrganizerOutcome::Engaged => "The engagement was fought; the journal keeps every play",
        OrganizerOutcome::DoctrineDeclared => "The line is ours from this period",
        OrganizerOutcome::DoctrineStudied => {
            "Studied: the hours went toward the line and are kept, and we do not hold it yet"
        }
        OrganizerOutcome::DoctrineNotDeclared => {
            "Not taken up, and no hours spent: we lost a line it stands on, or it is not open yet"
        }
        OrganizerOutcome::DoctrineFundsShort => {
            "Not taken up: our account could not pay its price this period. The hours studied are kept"
        }
        OrganizerOutcome::CampaignDeclared => "Campaign declared: our programme is pledged",
        OrganizerOutcome::CandidacyFiled => "Filed: our member stands for the seat; the fee is owed",
        OrganizerOutcome::FilingFeeShort => {
            "Not filed: our account could not pay the fee this period; nothing was spent"
        }
        OrganizerOutcome::CanvassMade => "Canvassed: the doors of our district know the programme",
        OrganizerOutcome::MembersSent => "The members' contact hours go where we sent them",
        OrganizerOutcome::BillMoved => "Moved: the bill goes to the body's vote",
        OrganizerOutcome::NoAuthorizedPractice => "No authorized practice",
    }
}

pub(super) fn response(value: OrganizerPartnerResponse) -> &'static str {
    match value {
        OrganizerPartnerResponse::Participated => "participated",
        OrganizerPartnerResponse::Refused => "declined",
        OrganizerPartnerResponse::NoResponse => "no response; consent is not inferred",
        OrganizerPartnerResponse::UnableToParticipate => "unable to participate",
        OrganizerPartnerResponse::NotRequested => "not requested",
    }
}

fn evidence_inspector(
    client: &OrganizerClient,
    view: &OrganizerView,
    period: u64,
) -> (String, String) {
    let saved = client.evidence.mode == EvidenceMode::Saved;
    let id = client.selected_evidence_id(period);
    let item = id.and_then(|id| client.lawful_evidence(id, period));
    let title = item.map_or_else(
        || "Reports we have".into(),
        |item| {
            let ids = client.evidence_ids(period);
            let index = ids
                .iter()
                .position(|id| *id == item.observation_id)
                .map_or(1, |i| i + 1);
            let title = match &item.report {
                OrganizerReport::Partner { facts, .. } => super::partner_copy::headline(facts),
                other => report_kind(other).to_owned(),
            };
            format!("{title} · {} of {}", index, ids.len())
        },
    );
    let mut text = item.map_or_else(|| {
        if id.is_some() && saved {
            "This reference is unavailable in this inspected view. Open Report Archive to browse at this period, or select another saved reference. The draft keeps the reference.".into()
        } else if id.is_some() {
            "The selected report is unavailable in this inspected view. Select another report or open Archive from a known subject.".into()
        } else if saved {
            "No saved references. Open Evidence and keep a report in the draft.".into()
        } else if period != view.period {
            "Select a known subject to browse its Archive at this period.".into()
        } else {
            "No acquired report is available at this period.".into()
        }
    }, |item| observation(view, item, period));
    if item.is_some_and(|r| !matches!(r.report, OrganizerReport::Partner { .. }))
        || client.evidence.mode == EvidenceMode::Subject(view.workplace_id)
    {
        text.push_str("\n\nREPORT SCOPE\nWorkplace reports do not establish aid delivery, household consumption or independent participation. Provider-private accounts remain undisclosed.");
    }
    if let EvidenceMode::Subject(id) = client.evidence.mode {
        let subject = if id == view.workplace_id {
            &view.workplace_label
        } else {
            partner(view, id)
        };
        let _ = write!(
            text,
            "\n{subject} · {} retained report(s) available at period {period}.",
            client.evidence_ids(period).len()
        );
    } else if period == view.period {
        let _ = write!(text, "\n{} recent and latest report(s) shown; {} acquired through committed period {}. Earlier reports remain in the Archive for their subject.", view.observations.len(), view.total_observation_count, view.period);
    } else {
        text.push_str("\nThe as-of total is unavailable. Each known subject has its own Archive at the inspected period.");
    }
    if saved {
        text.push_str("\n\nCURRENT PERSONAL DRAFT · saved references are present-day notebook context, not a historical reconstruction.");
    }
    if let Some(id) = id {
        text.push_str(
            match (client.evidence_is_saved(id), period == view.period) {
                (true, true) => "\n\nIN PERSONAL DRAFT",
                (false, true) => "\n\nNOT IN PERSONAL DRAFT",
                (true, false) => "\n\nIN CURRENT PERSONAL DRAFT",
                (false, false) => "\n\nNOT IN CURRENT PERSONAL DRAFT",
            },
        );
    }
    text.push_str(
        "\n\nReferences are personal presentation, not new knowledge or executable instructions.",
    );
    (title, text)
}

/// The title of a reading whose body is written elsewhere; empty where no reading is open.
const fn plain_title(open: OrganizerInspector) -> &'static str {
    match open {
        OrganizerInspector::Hearing => "Wayne representation hearing",
        OrganizerInspector::Meeting => super::meeting::TITLE,
        OrganizerInspector::Events => super::events::TITLE,
        OrganizerInspector::ClosingReport => super::closing_report::TITLE,
        OrganizerInspector::StrikeFund => super::strike_fund::TITLE,
        OrganizerInspector::Abroad => super::abroad::TITLE,
        OrganizerInspector::StrikeSites => super::strike_sites::TITLE,
        OrganizerInspector::OrganizeSites => super::organize_sites::TITLE,
        OrganizerInspector::Tenants => super::tenants::TITLE,
        OrganizerInspector::Detention => super::detention::TITLE,
        OrganizerInspector::Doctrine => super::doctrine::TITLE,
        OrganizerInspector::Campaign => super::campaign::TITLE,
        OrganizerInspector::Government => super::government::TITLE,
        OrganizerInspector::Election => super::election_notice::TITLE,
        OrganizerInspector::Contact => super::contact::TITLE,
        OrganizerInspector::Practices => "Everything we can do",
        OrganizerInspector::Review => "Look over the plan",
        OrganizerInspector::Notes => "Personal notes",
        _ => "",
    }
}

/// The title and body of the inspector `open` for the period.
pub(super) fn inspector(
    client: &OrganizerClient,
    open: OrganizerInspector,
    period: u64,
) -> (String, String) {
    let Some(view) = &client.view else {
        return (
            "Organization".into(),
            "Awaiting the lawful campaign situation.".into(),
        );
    };
    match open {
        OrganizerInspector::CountyLedger
        | OrganizerInspector::CountyRoster
        | OrganizerInspector::CountySession
        | OrganizerInspector::FoodRun => super::county::inspector(client, open, period),
        OrganizerInspector::Evidence => evidence_inspector(client, view, period),
        OrganizerInspector::Relationships => {
            let mut text = format!("CURRENT COMMUNICATION AGREEMENTS · committed period {}\nAn agreement permits a scoped exchange; it does not grant control over the partner or imply workforce-wide membership.\n\n", view.period);
            if period != view.period {
                let _ = writeln!(text, "Held history is period {period}. These agreement terms describe the current committed period {}; they are not a reconstruction of historical agreements.\n", view.period);
            }
            for agreement in &view.agreements {
                let active = agreement.valid_from_period <= view.period
                    && view.period <= agreement.valid_through_period;
                let _ = writeln!(
                    text,
                    "{}\n{} · periods {}–{}\n{}\n",
                    partner(view, agreement.partner_actor_id),
                    if active {
                        "IN SCOPE AT CURRENT PERIOD"
                    } else {
                        "OUTSIDE CURRENT PERIOD"
                    },
                    agreement.valid_from_period,
                    agreement.valid_through_period,
                    if agreement.source_product_id.is_some() {
                        "Supported by consumed contact evidence."
                    } else {
                        "Captured opening agreement · Designed."
                    }
                );
            }
            ("Relationships and cooperation".into(), text)
        }
        OrganizerInspector::Direction => ("Our routine".into(), whose_hours(view, period)),
        OrganizerInspector::Receipts => {
            let visible = view
                .receipts
                .iter()
                .filter(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
                .count();
            let mut text = if period == view.period {
                format!("RECENT COMMITTED PRACTICE HISTORY\nShowing {visible} recent receipt(s) of {} committed through period {}. Open Our practice Archive for older receipts at the inspected period.\nFactory output and maintenance recovery remain separate from organizational outcomes.\n\n", view.total_receipt_count, view.period)
            } else {
                "RECENT COMMITTED PRACTICE HISTORY\nThe as-of total is unavailable. Open Our practice Archive for receipts at the inspected period.\nFactory output and maintenance recovery remain separate from organizational outcomes.\n\n".into()
            };
            let visible_receipts = view
                .receipts
                .iter()
                .filter(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
                .rev();
            for receipt in visible_receipts {
                let _ = writeln!(text, "PERIOD {} · {}\n{} · {} organizer-hours spent\nPartner: {}\n{} evidence record(s). {}\n", receipt.period,
                    if receipt.standing_work { "Standing work" } else { choice(receipt.choice) }, outcome(receipt.outcome), receipt.hours_spent,
                    response(receipt.partner_response), receipt.observation_ids.len(),
                    if receipt.contact_product_id.is_some() { "Completed contact evidence can support a later report-exchange commitment." } else { "No new contact product was produced by this practice." });
            }
            if period == view.period
                && !view
                    .receipts
                    .iter()
                    .any(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
            {
                text.push_str(if view.total_receipt_count > 0 && period > 0 { "No receipt for this period is included in the available window. Open Our practice Archive for the inspected period." } else { "No practice has completed at this period." });
            }
            text.push_str(&aid_history(client, period));
            text.push_str(&collection_history(client, view, period));
            text.push_str(&encounter_history(client, view, period));
            ("Practice receipts and aftermath".into(), text)
        }
        // A reading whose body is written elsewhere, and no reading at all.
        _ => (plain_title(open).into(), String::new()),
    }
}

fn collection_detail(client: &OrganizerClient, view: &OrganizerView) -> String {
    let Some(m) = client
        .collection_preview()
        .filter(|m| m.period == view.period && m.actor_id == view.actor_id)
    else {
        return "No authenticated current collection terms. Refresh before choosing collection."
            .into();
    };
    let Some(resolves) = view.period.checked_add(1) else {
        return "Collection period exceeds the campaign bound.".into();
    };
    let consent = match m.cash_consent {
        OrganizerGiftConsent::Accept => "accepted independently",
        OrganizerGiftConsent::Refuse => "refused independently",
    };
    let displacement = if view.standing.authorized {
        format!(
            "Replaces saved neighborhood work this period ({} organizer-hours if eligible).",
            view.contact_hours
        )
    } else {
        "Saved neighborhood work is paused; collection runs once.".into()
    };
    let mut source = String::with_capacity(64);
    for byte in m.source_hash {
        let _ = write!(source, "{byte:02x}");
    }
    format!("Contributor: {} (participant {}). Designed terms verified at period {}; source {}.\nVoluntary household gift: up to {}; {} shared material hours. Independent cash consent: {}. Protected cash floor: {}; mandatory protected needs and due payments are checked at close. Protected consumption and closing stocks come first. If a fully funded essential need remains unmet, the household keeps its refund. An unmet service without full funding blocks the gift. A positive amount below the cap is a partial gift and still uses the fixed hours. Organization cash now: {}.\nResolves period {}. {} No cash or time is reserved. Later aid needs its own ruling; no immediate membership, agreement or time gain.", m.contributor_label, m.contributor_id, m.period, source, crate::human_numbers::money(m.maximum_cash_micros), crate::observer_ui::grouped(m.collection_hours), consent, crate::human_numbers::money(m.protected_cash_floor_micros), crate::human_numbers::money(m.organization_cash_micros), resolves, displacement)
}

fn collection_outcome(outcome: OrganizerCollectionOutcome) -> &'static str {
    match outcome {
        OrganizerCollectionOutcome::Collected => "Collected in full",
        OrganizerCollectionOutcome::PartiallyCollected => "Partially collected",
        OrganizerCollectionOutcome::CashConsentRefused => "Household cash consent was refused",
        OrganizerCollectionOutcome::ProtectedConsumptionUnmet => "Household consumption is unmet",
        OrganizerCollectionOutcome::ProtectedServiceUnmet => {
            "An unmet essential service lacked full funding"
        }
        OrganizerCollectionOutcome::ProtectedClosingStockUnmet => {
            "Protected closing pantry or stocks are unmet"
        }
        OrganizerCollectionOutcome::DuePaymentUnmet => "Outstanding protected payments remain due",
        OrganizerCollectionOutcome::InsufficientCash => {
            "No eligible cash remains after the protected floor and service refunds"
        }
        OrganizerCollectionOutcome::InsufficientContributionTime => {
            "Insufficient actual authorized household time"
        }
    }
}

pub(super) fn collection_result(row: &OrganizerCollectionResolution) -> String {
    format!("Requested {}; collected {}; {} shared material hours. Result: {}. Original ruling resolved; no standing fallback. A collected gift can fund later aid; no membership, agreement or time gain is credited.", crate::human_numbers::money(row.fact.requested_cash_micros), crate::human_numbers::money(row.fact.collected_cash_micros), crate::observer_ui::grouped(row.fact.performed_hours), collection_outcome(row.fact.outcome))
}

fn collection_history(client: &OrganizerClient, view: &OrganizerView, period: u64) -> String {
    let mut text = String::new();
    for row in client.collection_resolutions.iter().filter(|r| {
        r.practice.actor_id == view.actor_id
            && r.fact.actor_id == view.actor_id
            && r.fact.period == r.practice.period
            && r.practice.period <= period
    }) {
        let _ = writeln!(
            text,
            "COLLECTION · original admission {}; actual resolution {}. {}",
            row.fact.admitted_period,
            row.fact.period,
            collection_result(row)
        );
    }
    text
}

/// The open inspector's title and body for the viewed period.
pub(super) fn inspector_text(
    client: &OrganizerClient,
    open: OrganizerInspector,
    session: &ObserverSession,
    (view_shown, god_mode): (Perspective, GodMode),
    classes: Option<&ClassGraphReading>,
) -> (String, String) {
    let (inspector_title, mut inspector_body) = inspector(client, open, session.viewed_tick);
    if open == OrganizerInspector::Meeting {
        inspector_body = super::meeting::reading(client, session, god_mode);
    }
    if open == OrganizerInspector::Events {
        inspector_body = super::events::reading(client, session, god_mode);
    }
    if open == OrganizerInspector::ClosingReport {
        inspector_body = super::closing_report::reading(client, session, classes);
    }
    if open == OrganizerInspector::StrikeFund {
        inspector_body = super::strike_fund::reading(client, session);
    }
    if open == OrganizerInspector::Abroad {
        inspector_body = super::abroad::reading(client, session, classes);
    }
    if open == OrganizerInspector::StrikeSites {
        inspector_body = super::strike_sites::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Tenants {
        inspector_body = super::tenants::reading(client, session);
    }
    if open == OrganizerInspector::OrganizeSites {
        inspector_body = super::organize_sites::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Detention {
        inspector_body = super::detention::reading(client, session);
    }
    if open == OrganizerInspector::Doctrine {
        inspector_body = super::doctrine::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Campaign {
        inspector_body = super::campaign::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Government {
        inspector_body = super::government::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Election {
        inspector_body = super::election_notice::reading(client, session, view_shown, god_mode);
    }
    if open == OrganizerInspector::Contact {
        inspector_body = super::contact::reading(client, session);
    }
    if open == OrganizerInspector::Hearing {
        let historical = session.viewed_tick != session.durable_tick;
        inspector_body = client.view.as_ref().map_or_else(String::new, |view| {
            if super::hearing::has_entry(client, session) {
                super::hearing::notice(view, session.viewed_tick, !historical)
            } else {
                "No hearing record is available for this period.".into()
            }
        });
    }
    if open == OrganizerInspector::Relationships {
        if let Some((OrganizerBodyDisclosure::Partial(part), body_scope)) = client.body_for(session)
        {
            if body_scope.period == session.viewed_tick {
                let _ = write!(inspector_body, "\nDISCLOSED PART OF CONTROLLED BODY\nBody ID: {} · key: {} / {}\nOnly disclosed collective and contributor incidence is shown; other incidence is unknown.", part.runtime_hyperedge_id, part.scenario, part.local_name);
            }
        }
    }
    (inspector_title, inspector_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_persistence::runtime_session::OrganizerMeetingOrder;
    use babylon_persistence::runtime_session::OrganizerReportBasis;

    fn aftermath(client: &OrganizerClient, view: &OrganizerView, period: u64) -> String {
        dispatch_practices(
            &super::super::workspace::dispatch_for_view(client, view, period)
                .expect("retained period"),
        )
    }

    use babylon_persistence::runtime_session::{
        OrganizerAgreement, OrganizerAidCashStatus, OrganizerAidKind, OrganizerAidOption,
        OrganizerCommand, OrganizerCommitment, OrganizerGiftConsent, OrganizerStandingWork,
    };

    #[test]
    fn reports_of_one_partner_are_told_apart_by_what_they_are_about() {
        let services = OrganizerReport::Partner {
            evidence_class: OrganizerReportBasis::Derived,
            facts: OrganizerPartnerFacts::EssentialServices { services: vec![] },
        };
        let maintenance = OrganizerReport::Maintenance {
            enabled_batches: 1,
            consumed_batches: 1,
            expired_batches: 0,
        };
        assert_eq!(report_topic(&services), "Services");
        assert_eq!(report_topic(&maintenance), "Maintenance");
    }

    #[test]
    fn agitation_and_its_refusals_are_named_in_plain_words() {
        let act = OrganizerChoice::Agitate { site: 7 };
        assert_eq!(choice(act), "Agitate nearby");
        assert_eq!(
            outcome(OrganizerOutcome::AgitationHeld),
            "Agitation held: readiness rises here and next door"
        );
        assert_eq!(
            refusal(OrganizerRefusal::AgitationUnavailable),
            "No agitation here: this campaign has no streets to agitate."
        );
        assert_eq!(
            refusal(OrganizerRefusal::ReadinessShort),
            "Not ready: the workplace needs more agitation before this call."
        );
        let card = approach(&view(), act);
        assert!(
            card.contains("Readiness rises there and next door, and fades each period"),
            "{card}"
        );
        assert!(
            card.starts_with("This campaign has no agitation terms\n"),
            "a campaign without terms states no hours: {card}"
        );
    }

    /// PER-56: the two cards of agitation are named by their places, and each states the hours one act
    /// costs and the readiness standing at its place.
    #[test]
    fn a_card_of_agitation_names_its_place_and_states_its_hours_and_readiness() {
        use super::super::workspace::{self, AGITATE_AT_WORKPLACE, AGITATE_IN_NEIGHBOURHOOD};
        assert_eq!(choice(AGITATE_AT_WORKPLACE), "Agitate at the workplace");
        assert_eq!(
            choice(AGITATE_IN_NEIGHBOURHOOD),
            "Agitate in the neighbourhood"
        );
        let mut view = view();
        for card in [AGITATE_AT_WORKPLACE, AGITATE_IN_NEIGHBOURHOOD] {
            assert_eq!(workspace::sited(&view, card), card, "no terms, no hex");
        }
        view.agitation = Some(babylon_practice_contract::OrganizerAgitationNotice {
            workplace_cell: 0x0872_ab2c_45ff_ffff,
            neighbourhood_cell: 0x0872_ab2c_44ff_ffff,
            agitation_hours: 2,
            workplace_readiness: 7,
            workplace_readiness_after_fade: 6,
            neighbourhood_readiness: 4,
        });
        let workplace = workspace::sited(&view, AGITATE_AT_WORKPLACE);
        let neighbourhood = workspace::sited(&view, AGITATE_IN_NEIGHBOURHOOD);
        assert_eq!(
            [workplace, neighbourhood],
            [
                OrganizerChoice::Agitate {
                    site: 0x0872_ab2c_45ff_ffff
                },
                OrganizerChoice::Agitate {
                    site: 0x0872_ab2c_44ff_ffff
                }
            ]
        );
        assert_eq!(workspace::placed(&view, workplace), AGITATE_AT_WORKPLACE);
        assert_eq!(
            workspace::placed(&view, neighbourhood),
            AGITATE_IN_NEIGHBOURHOOD
        );
        assert_eq!(
            choice_in(Some(&view), workplace),
            "Agitate at the workplace"
        );
        assert_eq!(
            choice_in(Some(&view), neighbourhood),
            "Agitate in the neighbourhood"
        );
        assert_eq!(choice_in(None, workplace), "Agitate nearby");
        let card = approach(&view, workplace);
        assert!(
            card.starts_with(
                "2 organizer-hours\nReadiness at the workplace: 7 of 16 · a call put now may ask up to 6 steps of pay\n"
            ),
            "{card}"
        );
        let card = approach(&view, neighbourhood);
        assert!(
            card.starts_with(
                "2 organizer-hours\nReadiness in the neighbourhood: 4 of 16\nReadiness at the workplace: 7 of 16 · "
            ),
            "{card}"
        );
    }

    #[test]
    fn each_practice_choice_heading_names_its_verb_and_cell_and_standing_controls_name_none() {
        use babylon_persistence::runtime_session::OrganizerHearingOffer;
        use babylon_practice_contract::{Band, PositionKey};
        let key = PositionKey {
            group: 0,
            band: Band::Bottom50,
            crew: None,
            at_work: 0,
            seeking: 0,
            units: 1,
        };
        for (value, expected) in [
            (
                OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
                "Investigate · Manage resources / Other actors\nAsk about work and output",
            ),
            (
                OrganizerChoice::Inquiry(OrganizerInquiry::MaintenanceReceived),
                "Investigate · Manage resources / Other actors\nAsk about maintenance",
            ),
            (
                OrganizerChoice::Reinforce,
                "Organize · Project power / Population\nReinforce workplace contact",
            ),
            (
                OrganizerChoice::ReviewContact(key),
                "Organize · Project power / Population\nCounty review contact",
            ),
            (
                super::super::workspace::AGITATE_AT_WORKPLACE,
                "Agitate · Project power / Population\nAgitate at the workplace",
            ),
            (
                super::super::workspace::AGITATE_IN_NEIGHBOURHOOD,
                "Agitate · Project power / Population\nAgitate in the neighbourhood",
            ),
            (
                OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
                "Organize · Project power / Population\nInvite with joint minutes",
            ),
            (
                OrganizerChoice::Collect,
                "Mutual aid · Manage resources / Population\nCollect a voluntary contribution",
            ),
            (
                OrganizerChoice::LocalAid,
                "Mutual aid · Manage resources / Population\nOrganize local aid",
            ),
            (
                OrganizerChoice::RemoteAid,
                "Mutual aid · Manage resources / Population\nOrganize remote solidarity",
            ),
            (
                OrganizerChoice::CallStrike {
                    asked_steps: 1,
                    workplace: None,
                },
                "Strike · Project power / Other actors\nCall a stoppage · ask 2.5%",
            ),
            (
                OrganizerChoice::CallStrike {
                    asked_steps: 4,
                    workplace: None,
                },
                "Strike · Project power / Other actors\nCall a stoppage · ask 10%",
            ),
            (
                OrganizerChoice::CallStrike {
                    asked_steps: 8,
                    workplace: None,
                },
                "Strike · Project power / Other actors\nCall a stoppage · ask 20%",
            ),
        ] {
            assert_eq!(heading(value), expected);
        }
        for control in [
            OrganizerChoice::Hold,
            OrganizerChoice::PauseStanding,
            OrganizerChoice::ResumeStanding,
            OrganizerChoice::WithdrawStrike,
        ] {
            assert_eq!(practice_line(control), None);
            assert_eq!(heading(control), choice(control));
            assert!(!heading(control).contains(" · "), "{control:?}");
        }
    }

    #[test]
    fn bounded_history_inspector_reports_total_and_routes_older_periods_to_archive() {
        let mut view = view();
        view.period = 325;
        view.total_receipt_count = 325;
        view.total_observation_count = 200;
        let client = OrganizerClient {
            view: Some(view.clone()),
            ..OrganizerClient::default()
        };
        let (_, text) = inspector(&client, OrganizerInspector::Receipts, 1);
        assert!(!text.contains("325"));
        assert!(text.contains("as-of total is unavailable"));
        assert!(text.contains("Open Our practice Archive"));
        assert!(!text.contains("No practice has completed"));
        assert!(
            aftermath(&OrganizerClient::default(), &view, 1).contains("Open Our practice Archive")
        );
        assert!(situation(&view, view.workplace_id, 1).contains("Open Cited workplace Archive"));

        let mut no_current_totals = view.clone();
        no_current_totals.total_receipt_count = 0;
        no_current_totals.total_observation_count = 0;
        assert_eq!(
            situation(&view, view.workplace_id, 1),
            situation(&no_current_totals, no_current_totals.workplace_id, 1)
        );
        assert_eq!(
            aftermath(&client, &view, 1),
            aftermath(&client, &no_current_totals, 1)
        );
        let without_totals = OrganizerClient {
            view: Some(no_current_totals),
            ..OrganizerClient::default()
        };
        assert_eq!(
            text,
            inspector(&without_totals, OrganizerInspector::Receipts, 1).1
        );
    }

    #[test]
    fn receipts_inspector_shows_accepted_aid_before_scheduled_dispatch() {
        use babylon_persistence::runtime_session::{OrganizerAidKind, OrganizerAidPending};
        let client = OrganizerClient {
            view: Some(view()),
            pending_aid: vec![OrganizerAidPending {
                allocation: babylon_persistence::runtime_session::OrganizerAllocation::Aid {
                    food_quantity: 4,
                    cash_micros: 18,
                },
                dispatch_support: crate::organizer::tests::aid_dispatch_fixture(),
                response: None,
                lost_quantity: 0,

                kind: OrganizerAidKind::Remote,
                original_commitment_id: [11; 32],
                material_commitment_id: [12; 32],
                mandate_id: [13; 32],
                admitted_period: 2,
                dispatch_period: 3,
                good_id: [14; 32],
                unit_id: [15; 32],
            }],
            ..OrganizerClient::default()
        };
        let (_, earlier) = inspector(&client, OrganizerInspector::Receipts, 1);
        assert!(!earlier.contains("Pending remote solidarity"));
        assert!(!earlier.contains("Scheduled dispatch"));
        let (_, admitted) = inspector(&client, OrganizerInspector::Receipts, 2);
        assert!(!admitted.contains("Pending remote solidarity"));
        assert!(!admitted.contains("Scheduled dispatch"));
        assert!(!admitted.contains("Surviving delivery awaits actual arrival"));
        let (_, dispatched) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(!dispatched.contains("Pending remote solidarity"));
        assert!(!dispatched.contains("Surviving delivery awaits actual arrival"));
        let (_, live) = inspector(&client, OrganizerInspector::Receipts, 5);
        assert!(live.contains("Pending remote solidarity: original admission 2; dispatch 3"));
        assert!(!dispatched.contains("Scheduled dispatch"));
        assert!(!dispatched.contains("Granted "));
        assert!(!dispatched.contains("Completed contact evidence"));
    }

    fn aid_history_client() -> OrganizerClient {
        use babylon_persistence::runtime_session::OrganizerAidTransfer;
        use babylon_persistence::runtime_session::{
            OrganizerAidMaterialPostings, OrganizerAidPending, OrganizerAidResolution,
            OrganizerFoodDelivery, OrganizerReceipt,
        };
        use babylon_practice_contract::OrganizerTimeUse;
        let mut view = view();
        view.period = 3;
        let row = OrganizerAidResolution {
            pending: OrganizerAidPending {
                allocation: babylon_persistence::runtime_session::OrganizerAllocation::Aid {
                    food_quantity: 4,
                    cash_micros: 18,
                },
                dispatch_support: crate::organizer::tests::aid_dispatch_fixture(),
                response: None,
                lost_quantity: 0,

                kind: OrganizerAidKind::Local,
                original_commitment_id: [11; 32],
                material_commitment_id: [12; 32],
                mandate_id: [13; 32],
                admitted_period: 2,
                dispatch_period: 3,
                good_id: [14; 32],
                unit_id: [15; 32],
            },
            support: OrganizerAidTransfer {
                cash_status: OrganizerAidCashStatus::Granted,
                original_commitment_id: [11; 32],
                material_commitment_id: [12; 32],
                mandate_id: [13; 32],
                dispatch_period: 3,
                period: 3,
                good_id: [14; 32],
                unit_id: [15; 32],
                status: OrganizerFoodDelivery::Granted {
                    granted_quantity: 4,
                },
                material_postings: OrganizerAidMaterialPostings {
                    dispatched_quantity: 4,
                    fulfillment_hours: 8,
                    payer_cash_granted_micros: 12,
                    lost_quantity: 0,
                },
            },
            practice: OrganizerReceipt {
                receipt_id: [18; 32],
                commitment_id: Some([11; 32]),
                actor_id: view.actor_id,
                period: 3,
                choice: OrganizerChoice::LocalAid,
                standing_work: false,
                outcome: OrganizerOutcome::AidPracticeUncompleted,
                hours_spent: 3,
                partner_actor_id: Some(94),
                partner_response: OrganizerPartnerResponse::Refused,
                observation_ids: vec![],
                contact_product_id: None,
                time_use: vec![OrganizerTimeUse {
                    contributor_id: 1,
                    actor_id: view.actor_id,
                    hours: 3,
                }],
            },
        };
        OrganizerClient {
            view: Some(view),
            aid_resolutions: vec![row],
            ..OrganizerClient::default()
        }
    }

    #[test]
    fn sender_history_keeps_cash_disposition_and_actual_freight_loss() {
        let mut client = aid_history_client();
        let row = &mut client.aid_resolutions[0];
        row.support.cash_status =
            babylon_persistence::runtime_session::OrganizerAidCashStatus::ReceivingRefused;
        row.support.material_postings.payer_cash_granted_micros = 0;
        row.support.material_postings.lost_quantity = 1;
        row.pending.dispatch_support = row.support.clone();
        let period = row.practice.period;
        let text = aid_history(&client, period);
        assert!(
            text.contains("Cash at dispatch P3: $0.00 (receiving refused)")
                && text.contains("Freight loss in P3: 1")
        );
        client.aid_resolutions[0].support.cash_status =
            babylon_persistence::runtime_session::OrganizerAidCashStatus::Unfunded;
        client.aid_resolutions[0].pending.dispatch_support =
            client.aid_resolutions[0].support.clone();
        assert!(aid_history(&client, period).contains("Cash at dispatch P3: $0.00 (unfunded)"));
    }

    fn aid_arrival_client() -> OrganizerClient {
        use babylon_persistence::runtime_session::{
            OrganizerAidMaterialPostings, OrganizerFoodDelivery,
        };
        use babylon_practice_contract::OrganizerTimeUse;
        let mut client = aid_history_client();
        let actor_id = client
            .view
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .actor_id;
        let row = &mut client.aid_resolutions[0];
        row.pending.kind = OrganizerAidKind::Remote;
        row.pending.allocation = babylon_persistence::runtime_session::OrganizerAllocation::Aid {
            food_quantity: 4,
            cash_micros: 0,
        };
        row.support.cash_status = OrganizerAidCashStatus::NotRequested;
        row.pending.dispatch_support.cash_status = OrganizerAidCashStatus::NotRequested;
        row.pending
            .dispatch_support
            .material_postings
            .payer_cash_granted_micros = 0;
        row.practice.choice = OrganizerChoice::RemoteAid;
        row.support.period = 5;
        row.practice.period = 5;
        row.practice.outcome = OrganizerOutcome::AidPracticeUncompleted;
        row.practice.hours_spent = 3;
        row.practice.time_use = vec![OrganizerTimeUse {
            contributor_id: 1,
            actor_id,
            hours: 3,
        }];
        row.practice.partner_actor_id = Some(95);
        row.practice.partner_response = OrganizerPartnerResponse::Refused;
        row.support.status = OrganizerFoodDelivery::Granted {
            granted_quantity: 3,
        };
        row.support.material_postings = OrganizerAidMaterialPostings {
            dispatched_quantity: 0,
            fulfillment_hours: 0,
            payer_cash_granted_micros: 0,
            lost_quantity: 0,
        };
        client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .period = 5;
        client
    }

    #[test]
    fn repaired_later_freight_keeps_original_cash_and_first_response_dates() {
        let mut client = aid_arrival_client();
        let row = &mut client.aid_resolutions[0];
        row.pending.allocation = OrganizerAllocation::Aid {
            food_quantity: 4,
            cash_micros: 37_000_000,
        };
        row.pending.dispatch_support.cash_status = OrganizerAidCashStatus::Granted;
        row.pending
            .dispatch_support
            .material_postings
            .payer_cash_granted_micros = 37_000_000;
        let mut first = row.practice.clone();
        first.period = row.pending.dispatch_period;
        first.receipt_id = babylon_practice_contract::organizer_receipt_id(
            [34; 16],
            first.actor_id,
            first.period,
            row.pending.original_commitment_id,
        )
        .expect("unique dispatch response");
        row.pending.response = Some(first);
        row.support.cash_status = OrganizerAidCashStatus::Granted;
        row.support.material_postings.lost_quantity = 1;
        row.pending.lost_quantity = 1;
        row.practice.outcome = OrganizerOutcome::AidResponseRetained;
        row.practice.receipt_id = babylon_practice_contract::organizer_receipt_id(
            [34; 16],
            row.practice.actor_id,
            row.practice.period,
            row.pending.original_commitment_id,
        )
        .expect("unique delivery receipt");
        row.practice.partner_response = OrganizerPartnerResponse::NotRequested;
        row.practice.partner_actor_id = None;
        row.practice.hours_spent = 0;
        row.practice.time_use.clear();
        let (_, text) = inspector(&client, OrganizerInspector::Receipts, 5);
        assert!(text.contains("Cash at dispatch P3: $37.00"), "{text}");
        assert!(
            text.contains("Freight loss in P5: 1")
                && text.contains("P3 partner response:")
                && text.contains("Additional coordination: 0"),
            "{text}"
        );
        assert!(
            !text.contains("37000000 cash micros") && !text.contains("gift paid $0.00"),
            "{text}"
        );
        let now = super::super::developments::current_support(&client.aid_resolutions, 5);
        assert!(
            now.contains("lost in P5") && !now.contains("$37") && !now.contains("partner response"),
            "{now}"
        );
        let current = client.aid_resolutions[0].practice.clone();
        let earlier = client.aid_resolutions[0]
            .pending
            .response
            .clone()
            .expect("first response");
        client.view.as_mut().expect("admitted P5").receipts = vec![earlier.clone(), current];
        let dispatch = super::super::workspace::dispatch(&client, 5).expect("current dispatch");
        let copy = dispatch_practices(&dispatch);
        assert!(
            copy.contains("Independent response retained")
                && copy.contains("Recorded P3:")
                && copy.contains("3 organizer-hours used then; no new coordination"),
            "{copy}"
        );
        assert!(
            !copy.contains("Independent response ·") && !copy.contains("3 organizer-hours spent"),
            "later freight cannot report earlier response as new work: {copy}"
        );
        assert_eq!(
            dispatch.history.practices[0].receipt, &earlier,
            "exact prior receipt remains in dated history"
        );
    }

    #[test]
    fn local_aid_history_separates_postings_from_coordination_and_preserves_gift_privacy() {
        let client = aid_history_client();
        let (_, local) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(
            local.contains("Local: original admission 2; dispatch 3; actual resolution 3."),
            "{local}"
        );
        assert!(local.contains("Granted 4 units."), "{local}");
        assert!(
            !local.contains("recipient consumption") && !local.contains("consumption credit"),
            "{local}"
        );
        assert!(local.contains("Actual material postings in period 3: dispatched food 4 units; donor household fulfillment 8 hours."), "{local}");
        assert!(
            local.contains("Cash at dispatch P3: $0.000012 (granted)"),
            "{local}"
        );
        assert!(
            !local.contains("reserved") && !local.contains("refunded"),
            "{local}"
        );
        assert!(
            local.contains("partner declined; coordination 3 hours"),
            "{local}"
        );
        assert!(
            local.contains("A declined practice never revokes a delivered gift"),
            "{local}"
        );
        assert!(!local.contains("coordination 8 hours"), "{local}");
        assert!(!local.contains(&"11".repeat(32)), "{local}");
    }

    #[test]
    fn routed_aid_dispatch_history_reports_actual_cost_without_crediting_delivery_or_coordination()
    {
        use babylon_persistence::runtime_session::OrganizerFoodDelivery;
        let mut client = aid_history_client();
        let row = &mut client.aid_resolutions[0];
        row.pending.kind = OrganizerAidKind::Remote;
        row.practice.choice = OrganizerChoice::RemoteAid;
        row.practice.outcome = OrganizerOutcome::AidAwaitingSupport;
        row.practice.hours_spent = 0;
        row.practice.time_use.clear();
        row.practice.partner_actor_id = None;
        row.practice.partner_response = OrganizerPartnerResponse::NotRequested;
        row.support.status = OrganizerFoodDelivery::AwaitingDelivery;
        row.support.material_postings.payer_cash_granted_micros = 0;
        row.support.cash_status = OrganizerAidCashStatus::Unfunded;
        row.pending.dispatch_support = row.support.clone();
        let (_, dispatched) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(
            dispatched.contains("Surviving freight remains pending"),
            "{dispatched}"
        );
        assert!(
            dispatched.contains("donor household fulfillment 8 hours"),
            "{dispatched}"
        );
        assert!(
            dispatched.contains("Cash at dispatch P3: $0.00 (unfunded)"),
            "{dispatched}"
        );
        assert!(dispatched.contains("coordination 0 hours"), "{dispatched}");
        assert!(!dispatched.contains("Granted "), "{dispatched}");
    }

    #[test]
    fn routed_food_only_arrival_history_has_no_cash_or_new_dispatch_fulfillment() {
        let client = aid_arrival_client();
        let (_, arrival) = inspector(&client, OrganizerInspector::Receipts, 5);
        assert!(
            arrival.contains("Remote: original admission 2; dispatch 3; actual resolution 5."),
            "{arrival}"
        );
        assert!(arrival.contains("Actual material postings in period 5: dispatched food 0 units; donor household fulfillment 0 hours."), "{arrival}");
        assert!(
            arrival.contains("Cash at dispatch P3: $0.00 (not requested)"),
            "{arrival}"
        );
        assert!(arrival.contains("Granted 3 units."), "{arrival}");
        assert!(
            arrival.contains("partner declined; coordination 3 hours"),
            "{arrival}"
        );
        assert!(
            !arrival.contains("donor household fulfillment 8 hours"),
            "{arrival}"
        );
        assert!(!arrival.contains("reserved $0.000018"), "{arrival}");
        assert!(
            !arrival.contains("Actual material postings in period 3"),
            "{arrival}"
        );
    }

    #[test]
    fn failed_food_keeps_independent_cash_grant_visible() {
        let mut client = aid_history_client();
        let row = client
            .aid_resolutions
            .first_mut()
            .expect("cash-grant copy fixture");
        row.support.status =
            babylon_persistence::runtime_session::OrganizerFoodDelivery::TerminalFailure;
        row.support.material_postings.dispatched_quantity = 0;
        row.support.material_postings.fulfillment_hours = 0;
        row.pending.dispatch_support = row.support.clone();
        row.pending.response = Some(row.practice.clone());
        let (_, text) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(
            text.contains("Terminal food failure; no food grant"),
            "{text}"
        );
        assert!(
            text.contains("Cash at dispatch P3: $0.000012 (granted)"),
            "{text}"
        );
        assert!(!text.contains("no support was granted"));
    }

    #[test]
    fn uncredited_food_stays_visible_without_qualifying_joint_work() {
        let mut client = aid_history_client();
        let row = client.aid_resolutions.first_mut().expect("copy fixture");
        row.pending.allocation = babylon_practice_contract::OrganizerAllocation::Aid {
            food_quantity: 1,
            cash_micros: 0,
        };
        row.support.status = babylon_persistence::runtime_session::OrganizerFoodDelivery::Granted {
            granted_quantity: 1,
        };
        row.support.cash_status = OrganizerAidCashStatus::NotRequested;
        row.support.material_postings.dispatched_quantity = 1;
        row.support.material_postings.fulfillment_hours = 2;
        row.support.material_postings.payer_cash_granted_micros = 0;
        row.pending.dispatch_support = row.support.clone();
        row.practice.outcome = OrganizerOutcome::NoQualifyingSupport;
        row.practice.hours_spent = 0;
        row.practice.time_use.clear();
        row.practice.partner_actor_id = None;
        row.practice.partner_response = OrganizerPartnerResponse::NotRequested;
        let (_, text) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(text.contains("Granted 1 units"), "{text}");
        assert!(!text.contains("consumption credit"), "{text}");
        assert!(
            text.contains("Support did not qualify joint work"),
            "{text}"
        );
        assert!(!text.contains("no grant"));
    }

    #[test]
    fn aid_history_filters_current_snapshot_rows_without_reconstructing_older_postings() {
        let client = aid_history_client();
        let (_, before) = inspector(&client, OrganizerInspector::Receipts, 2);
        assert!(!before.contains("Granted 4 units"), "{before}");
        assert!(!before.contains("Actual material postings"), "{before}");

        // A later Ready snapshot carries only its actual current support row.
        // Historical inspection must not reconstruct its earlier dispatch costs.
        let client = aid_arrival_client();
        let (_, historical) = inspector(&client, OrganizerInspector::Receipts, 4);
        assert!(!historical.contains("actual resolution 5"), "{historical}");
        assert!(
            !historical.contains("Actual material postings"),
            "{historical}"
        );
        assert!(!historical.contains("Cash at dispatch P3:"), "{historical}");
        assert!(
            !historical.contains("Actual material postings in period 3"),
            "{historical}"
        );
    }

    fn aid_preview() -> babylon_persistence::runtime_session::OrganizerMaterialAidPreview {
        use babylon_persistence::runtime_session::{
            OrganizerAidCapacity, OrganizerAidOrdinaryOffer, OrganizerAidRouteStage,
            OrganizerAidTransportPreview, OrganizerMaterialAidPreview,
        };
        OrganizerMaterialAidPreview {
            initial_food_quantity: 1,
            initial_cash_micros: 0,
            cash_receiving_consent:
                babylon_persistence::runtime_session::OrganizerGiftConsent::Accept,
            kind: babylon_persistence::runtime_session::OrganizerAidKind::Remote,
            mandate_id: [1; 32],
            period: 0,
            donor_id: [2; 32],
            recipient_actor_id: 95,
            good_id: [4; 32],
            unit_id: [5; 32],
            food: Some(OrganizerAidFoodPreview {
                donor_stock: 12,
                own_need: 4,
                grams_per_unit: 1000,
                ordinary_offer: Some(OrganizerAidOrdinaryOffer {
                    seller_id: [6; 32],
                    unit_price: 25,
                }),
                labor_unit_id: [7; 32],
                fulfillment_hours_per_unit: 2,
                time: None,
                transport: OrganizerAidTransportPreview::Routed {
                    route_id: [8; 32],
                    from_node_id: [9; 32],
                    to_node_id: [10; 32],
                    stages: vec![OrganizerAidRouteStage {
                        stage_index: 0,
                        from_node_id: [9; 32],
                        to_node_id: [10; 32],
                        travel_periods: 2,
                        loss_ppm: 15000,
                        departure_period: 1,
                        capacities: vec![OrganizerAidCapacity {
                            corridor_id: [11; 32],
                            remaining_grams: Some(4000),
                        }],
                    }],
                },
            }),
            funding: OrganizerAidFunding::Organization { cash_micros: 120 },
            maximum_quantity: 8,
            maximum_cash_micros: 10,
            coordination_hours: 3,
            receiving_consent: babylon_persistence::runtime_session::OrganizerGiftConsent::Accept,
        }
    }

    fn aid_options() -> Vec<OrganizerAidOption> {
        [
            (OrganizerAidKind::Local, 94, "Harbor pantry collective"),
            (OrganizerAidKind::Remote, 95, "Northern relief association"),
        ]
        .into_iter()
        .map(
            |(kind, partner_actor_id, partner_label)| OrganizerAidOption {
                kind,
                partner_actor_id,
                partner_label: partner_label.into(),
                coordination_hours: 3,
                receiving_consent: OrganizerGiftConsent::Accept,
            },
        )
        .collect()
    }

    #[test]
    fn aid_terms_distinguish_gift_sale_past_time_and_uncertain_shared_route() {
        let preview = aid_preview();
        let text = aid_terms(&preview);
        assert!(text.contains("protected surplus: 8"));
        assert!(text.contains("Independent cash cap: $0.00001, separate from food"));
        assert!(text.contains("food price: $0.000025"));
        assert!(text.contains("No closed household time receipt"));
        assert!(text.contains("Earliest possible arrival: period 3; not a delivery guarantee"));
        assert!(text.contains("4,000 grams; commercial freight competes"));
        assert!(text.contains("no cash, food, freight or time is reserved"));
        assert!(text.contains("no agreement is guaranteed"));
    }

    #[test]
    fn aid_card_keeps_food_refusal_separate_from_available_cash_receiving() {
        let mut view = view();
        view.period = 0;
        view.aid_options = aid_options();
        view.aid_options[1].receiving_consent = OrganizerGiftConsent::Refuse;
        let mut terms = aid_preview();
        terms.receiving_consent = OrganizerGiftConsent::Refuse;
        let client = OrganizerClient {
            view: Some(view.clone()),
            aid: vec![terms],
            ..OrganizerClient::default()
        };

        assert!(
            client.choice_available(OrganizerChoice::RemoteAid),
            "accepted cash receiving keeps the mixed-consent choice available"
        );
        let text = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(
            text.contains("Current recipient receiving consent: food refused; cash accepted"),
            "{text}"
        );
        assert!(!text.contains("gift unavailable"), "{text}");
        assert!(
            text.contains("later practice needs a separate agreement"),
            "{text}"
        );
    }

    #[test]
    fn local_food_only_review_keeps_pantry_and_hours_independent_of_cash_funding() {
        let mut view = view();
        view.period = 0;
        view.aid_options = aid_options();
        let mut terms = aid_preview();
        terms.kind = OrganizerAidKind::Local;
        terms.recipient_actor_id = 94;
        terms.funding = OrganizerAidFunding::Unavailable;
        terms
            .food
            .as_mut()
            .expect("the fixture carries food terms")
            .transport = babylon_persistence::runtime_session::OrganizerAidTransportPreview::Local;
        let client = OrganizerClient {
            view: Some(view.clone()),
            aid: vec![terms],
            preview: Some(OrganizerPreview {
                review: None,
                allocation: OrganizerAllocation::Aid {
                    food_quantity: 1,
                    cash_micros: 0,
                },
                choice: OrganizerChoice::LocalAid,
                current_period: 0,
                resolves_period: 1,
                available_hours: 16,
                required_hours: 0,
                replaces_standing_work: false,
                refusal: None,
                observations: vec![],
            }),
            ..OrganizerClient::default()
        };

        assert!(
            client.choice_available(OrganizerChoice::LocalAid),
            "food receiving permits the food-only choice without cash funding"
        );
        let detail = client_approach(&client, &view, OrganizerChoice::LocalAid);
        let review = review(&client, false, false, false);
        assert!(
            review.contains("Selected: 1 food parcels and $0"),
            "{review}"
        );
        for text in [&detail, &review] {
            assert!(text.contains("protected surplus: 8"), "{text}");
            assert!(
                text.contains("Fulfillment: 2 household hours per dispatched unit"),
                "{text}"
            );
            assert!(text.contains("Cash funding unavailable"), "{text}");
            assert!(
                text.contains("Local food can reach the pantry in its dispatch period; the donor's own food needs and available household hours still constrain fulfillment"),
                "{text}"
            );
            assert!(!text.contains("own needs, cash and time"), "{text}");
        }
        assert!(
            review.contains("They decide for themselves whether to take part"),
            "{review}"
        );
    }

    #[test]
    fn aid_cards_show_selected_partner_dates_and_current_consent() {
        for (kind, selected, label, other_label) in [
            (
                OrganizerAidKind::Local,
                OrganizerChoice::LocalAid,
                "Harbor pantry collective",
                "Northern relief association",
            ),
            (
                OrganizerAidKind::Remote,
                OrganizerChoice::RemoteAid,
                "Northern relief association",
                "Harbor pantry collective",
            ),
        ] {
            let mut view = view();
            view.period = 0;
            view.aid_options = aid_options();
            let mut preview = aid_preview();
            preview.kind = kind;
            preview.recipient_actor_id = if kind == OrganizerAidKind::Local {
                94
            } else {
                95
            };
            if kind == OrganizerAidKind::Local {
                preview.food.as_mut().expect("food offer").transport =
                    babylon_persistence::runtime_session::OrganizerAidTransportPreview::Local;
            }
            let client = OrganizerClient {
                view: Some(view.clone()),
                aid: vec![preview],
                ..OrganizerClient::default()
            };
            let text = client_approach(&client, &view, selected);
            assert!(text.contains(label), "{text}");
            assert!(!text.contains(other_label), "{text}");
            assert!(text.contains("Material preview: period 0"), "{text}");
            assert!(
                text.contains("Scheduled material resolution: period 1"),
                "{text}"
            );
            assert!(
                text.contains("Current recipient receiving consent: food accepted; cash accepted"),
                "{text}"
            );
            assert!(
                text.contains("later practice needs a separate agreement"),
                "{text}"
            );
            assert!(
                text.contains("no cash, food, freight or time is reserved"),
                "{text}"
            );
        }
    }

    #[test]
    fn aid_card_refuses_unattributed_or_stale_terms_without_fabricating_identity_or_date() {
        let mut view = view();
        view.period = 0;
        view.aid_options = aid_options();
        let mut client = OrganizerClient {
            view: Some(view.clone()),
            aid: vec![aid_preview()],
            ..OrganizerClient::default()
        };
        let label = "Northern relief association";
        for options in [
            vec![],
            vec![view.aid_options[0].clone()],
            vec![view.aid_options[1].clone(), view.aid_options[1].clone()],
            vec![OrganizerAidOption {
                partner_actor_id: 1,
                ..view.aid_options[1].clone()
            }],
            vec![OrganizerAidOption {
                partner_label: " ".into(),
                ..view.aid_options[1].clone()
            }],
            vec![OrganizerAidOption {
                receiving_consent: OrganizerGiftConsent::Refuse,
                ..view.aid_options[1].clone()
            }],
        ] {
            let mut unattributed = view.clone();
            unattributed.aid_options = options;
            let text = client_approach(&client, &unattributed, OrganizerChoice::RemoteAid);
            assert!(text.contains("UNAVAILABLE"), "{text}");
            assert!(text.contains("Refresh before choosing aid"), "{text}");
            assert!(!text.contains(label), "{text}");
            assert!(!text.contains("Harbor pantry collective"), "{text}");
        }
        view.period = 1;
        client.view = Some(view.clone());
        let stale = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(
            stale.contains("No authenticated current material terms"),
            "{stale}"
        );
        assert!(stale.contains("Refresh before choosing aid"), "{stale}");
        assert!(!stale.contains("Current pantry"), "{stale}");
        assert!(!stale.contains("protected surplus: 8"), "{stale}");
        assert!(!stale.contains(label), "{stale}");
        assert!(
            !stale.contains("Current recipient receiving consent: food accepted; cash accepted"),
            "{stale}"
        );

        view.period = u64::MAX;
        client.view = Some(view.clone());
        client.aid[0].period = u64::MAX;
        let overflow = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(
            overflow.contains(&format!("Material preview: period {}", u64::MAX)),
            "{overflow}"
        );
        assert!(
            overflow.contains("Scheduled material resolution unavailable"),
            "{overflow}"
        );
        assert!(
            !overflow.contains("Scheduled material resolution: period 0"),
            "{overflow}"
        );

        view.aid_options[1].receiving_consent = OrganizerGiftConsent::Refuse;
        client.aid[0].receiving_consent = OrganizerGiftConsent::Refuse;
        let refused = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(refused.contains(label), "{refused}");
        assert!(
            refused.contains("Current recipient receiving consent: food refused; cash accepted"),
            "{refused}"
        );
        assert!(
            refused.contains("later practice needs a separate agreement"),
            "{refused}"
        );
    }

    fn pending_remote_card_client(period: u64) -> OrganizerClient {
        use babylon_persistence::runtime_session::OrganizerAidPending;
        let mut view = view();
        view.period = period;
        view.aid_options = aid_options()
            .into_iter()
            .filter(|option| option.kind == OrganizerAidKind::Local)
            .collect();
        let mut remote = aid_preview();
        remote.period = period;
        let pending = OrganizerAidPending {
            allocation: babylon_persistence::runtime_session::OrganizerAllocation::Aid {
                food_quantity: 4,
                cash_micros: 18,
            },
            dispatch_support: crate::organizer::tests::aid_dispatch_fixture(),
            response: None,
            lost_quantity: 0,

            kind: remote.kind,
            original_commitment_id: [11; 32],
            material_commitment_id: [12; 32],
            mandate_id: remote.mandate_id,
            admitted_period: 0,
            dispatch_period: 1,
            good_id: remote.good_id,
            unit_id: remote.unit_id,
        };
        let mut local = remote.clone();
        local.kind = OrganizerAidKind::Local;
        local.recipient_actor_id = 94;
        local.food.as_mut().expect("food offer").transport =
            babylon_persistence::runtime_session::OrganizerAidTransportPreview::Local;
        OrganizerClient {
            view: Some(view),
            aid: vec![remote, local],
            pending_aid: vec![pending],
            ..OrganizerClient::default()
        }
    }

    #[test]
    fn pending_support_card_uses_original_dates_and_keeps_new_admission_disabled() {
        for period in [0, 1, 4] {
            let client = pending_remote_card_client(period);
            let text = client_approach(
                &client,
                client
                    .view
                    .as_ref()
                    .expect("the fixture set the optional field before this read"),
                OrganizerChoice::RemoteAid,
            );
            assert!(
                text.contains("Original admission: period 0; dispatch: period 1"),
                "{text}"
            );
            assert!(text.contains("Practice history"), "{text}");
            assert!(
                text.contains("Another remote solidarity ruling remains unavailable"),
                "{text}"
            );
            if period == 0 {
                assert!(text.contains("awaits its scheduled dispatch"), "{text}");
                assert!(!text.contains("in transit"), "{text}");
            } else {
                assert!(
                    text.contains("remains in transit; arrival is not yet credited"),
                    "{text}"
                );
            }
            assert!(!text.contains("Refresh"), "{text}");
            assert!(!text.contains("consent is unverified"), "{text}");
            assert!(!text.contains("Scheduled material resolution"), "{text}");
            assert!(!client.choice_available(OrganizerChoice::RemoteAid));
            assert!(client.choice_available(OrganizerChoice::LocalAid));
            assert!(client.choice_available(OrganizerChoice::Hold));
        }
    }

    #[test]
    fn pending_support_card_preserves_missing_evidence_and_consent_refusal() {
        let mut missing = pending_remote_card_client(1);
        missing.aid.clear();
        let text = client_approach(
            &missing,
            missing
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            OrganizerChoice::RemoteAid,
        );
        assert!(
            text.contains("No authenticated current material terms"),
            "{text}"
        );
        assert!(!text.contains("remains in transit"), "{text}");

        let mut unrelated = pending_remote_card_client(1);
        unrelated.pending_aid[0].mandate_id = [99; 32];
        let text = client_approach(
            &unrelated,
            unrelated
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            OrganizerChoice::RemoteAid,
        );
        assert!(text.contains("Recipient attribution unavailable"), "{text}");
        assert!(!text.contains("remains in transit"), "{text}");

        let mut refused = pending_remote_card_client(1);
        refused.aid[0].receiving_consent = OrganizerGiftConsent::Refuse;
        let mut option = aid_options().remove(1);
        option.receiving_consent = OrganizerGiftConsent::Refuse;
        refused
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .aid_options
            .push(option);
        let text = client_approach(
            &refused,
            refused
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            OrganizerChoice::RemoteAid,
        );
        assert!(
            text.contains("Current recipient receiving consent: food refused; cash accepted"),
            "{text}"
        );
        assert!(!text.contains("remains in transit"), "{text}");
        assert!(!refused.choice_available(OrganizerChoice::RemoteAid));
    }

    #[test]
    fn accepted_aid_keeps_resolution_and_later_coordination_separate_from_committed_practice_hours()
    {
        for (selected, kind) in [
            (OrganizerChoice::LocalAid, OrganizerAidKind::Local),
            (OrganizerChoice::RemoteAid, OrganizerAidKind::Remote),
        ] {
            let mut view = view();
            view.available_hours = 1;
            view.aid_options = aid_options();
            let mut preview = aid_preview();
            preview.kind = kind;
            preview.recipient_actor_id = if kind == OrganizerAidKind::Local {
                94
            } else {
                95
            };
            preview.period = view.period;
            let commitment = OrganizerCommitment {
                command: OrganizerCommand {
                    meeting: OrganizerMeetingOrder::default(),
                    allocation: OrganizerAllocation::None,
                    campaign_id: [3; 16],
                    actor_id: view.actor_id,
                    authority_id: view.authority_id,
                    expected_period: view.period,
                    content_digest: view.content_digest,
                    resource_digest: view.resource_digest,
                    nonce: [4; 16],
                    choice: selected,
                },
                resolves_period: 6,
                commitment_id: [5; 32],
            };
            let mut client = OrganizerClient {
                view: Some(view.clone()),
                aid: vec![preview],
                commitment: Some(commitment),
                ..OrganizerClient::default()
            };
            let text = review(&client, false, false, false);
            assert!(
                text.contains("ACCEPTED · material resolution period 6"),
                "{text}"
            );
            assert!(text.contains("Later coordination: 3 hours"), "{text}");
            assert!(
                text.contains(
                    "positive cash or consumed food, subject to finite contributions and independent authorization"
                ),
                "{text}"
            );
            assert!(text.contains("no coordination time is reserved"), "{text}");
            assert!(!text.contains("organizer-hours committed"), "{text}");
            client.aid.clear();
            let missing = review(&client, false, false, false);
            assert!(
                missing.contains("Current material terms are unavailable"),
                "{missing}"
            );
            assert!(
                !missing.contains("later coordination: 0 hours"),
                "{missing}"
            );
            for (choice, hours) in [
                (OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost), 12),
                (OrganizerChoice::Reinforce, 8),
            ] {
                client
                    .view
                    .as_mut()
                    .expect("the fixture set the optional field before this borrow")
                    .available_hours = 16;
                client
                    .commitment
                    .as_mut()
                    .expect("the fixture set the optional field before this borrow")
                    .command
                    .choice = choice;
                let practice = review(&client, false, false, false);
                assert!(
                    practice.contains(&format!("{hours} of our 16 promised organizer-hours")),
                    "{practice}"
                );
                assert!(practice.contains("SET FOR PERIOD 6"), "{practice}");
            }
        }
    }

    #[test]
    fn workplace_publication_is_disclosed_only_for_the_captured_route() {
        let mut view = view();
        assert!(!approach(&view, OrganizerChoice::Reinforce).contains("public record"));
        view.public_workplace_contact = true;
        assert!(approach(&view, OrganizerChoice::Reinforce).contains("public record"));
        assert!(!approach(&view, OrganizerChoice::Hold).contains("public record"));
    }

    /// ADR341 D3: after its final period the campaign returns the world state. The closing report
    /// names the period it ended after, from the duration, says the world is saved, gives the world
    /// hash, and sums up the organization from the last committed view.
    #[test]
    fn the_closing_report_returns_the_saved_world_after_the_final_period() {
        use babylon_kernel::clock::CampaignDuration;
        use babylon_persistence::identity::CampaignId;
        use uuid::Uuid;
        let mut view = view();
        view.period = 260;
        view.total_receipt_count = 31;
        view.total_observation_count = 12;
        let client = OrganizerClient {
            view: Some(view),
            ..OrganizerClient::default()
        };
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(7)));
        session.ready(260, None);
        session.duration = Some(CampaignDuration::Finite { final_period: 260 });
        session.world_hash = Some("ab".repeat(32));
        let report = closing_report(&client, &session);
        assert!(
            report.starts_with("CAMPAIGN COMPLETE · ENDED AFTER PERIOD 260\n"),
            "{report}"
        );
        assert!(report.contains("No period 261 runs."), "{report}");
        assert!(
            report.contains("The world is saved: each completed period was saved as it closed."),
            "{report}"
        );
        assert!(
            report.contains(&format!("World hash: {}", "ab".repeat(32))),
            "{report}"
        );
        assert!(
            report.contains("Fixture collective at period 260: 16 organizer-hours committed"),
            "{report}"
        );
        assert!(
            report.contains("31 practice receipts and 12 reports retained"),
            "{report}"
        );
        session.world_hash = None;
        let client = OrganizerClient::default();
        let report = closing_report(&client, &session);
        assert!(
            report.contains("World hash: unavailable in this observation"),
            "{report}"
        );
        assert!(
            report.contains("The organization's last reading is not loaded."),
            "{report}"
        );
        assert!(!report.contains(" 0 "), "no invented zero: {report}");
    }

    fn view() -> OrganizerView {
        OrganizerView {
            doctrine: None,
            meeting: None,
            agitation: None,
            agitation_readiness: Vec::new(),
            state_nodes_used: Vec::new(),
            period: 5,
            actor_id: 90,
            authority_id: [1; 16],
            organization_label: "Fixture collective".into(),
            workplace_id: 91,
            workplace_label: "Fixture workplace".into(),
            workplace_partner_id: 92,
            workplace_partner_label: "Fixture workplace contacts".into(),
            neighborhood_partner_id: 93,
            neighborhood_partner_label: "Fixture neighborhood contacts".into(),
            available_hours: 16,
            inquiry_hours: 12,
            contact_hours: 8,
            public_workplace_contact: false,
            content_digest: [2; 32],
            resource_digest: [3; 32],
            standing: OrganizerStandingWork {
                partner_actor_id: 93,
                authorized: false,
                paused_reason: Some(OrganizerPauseReason::Explicit),
            },
            agreements: vec![],
            total_observation_count: 0,
            observations: vec![],
            total_receipt_count: 0,
            receipts: vec![],
            positions: vec![],
            aid_partners: vec![],
            hearing: None,
            hearing_receipt: None,
            hearing_review: None,
            strike: None,
            aid_options: vec![],
            other_strike_workplaces: Vec::new(),
            strike_forecast: Vec::new(),
            county_workplaces: Vec::new(),
            county_landlords: Vec::new(),
            county_lender: None,
            county_doors: None,
            landlords: Vec::new(),
            lender: None,
            without_homes: None,
            investigated_workplaces: Vec::new(),
            organizing_demands: Vec::new(),
            county_forecast: Vec::new(),
            won_contracts: Vec::new(),
            pay_cuts: None,
        }
    }

    fn inquiry_client(period: u64) -> OrganizerClient {
        use babylon_persistence::runtime_session::OrganizerPreview;

        let mut view = view();
        view.period = period;
        view.standing.authorized = true;
        view.standing.paused_reason = None;
        OrganizerClient {
            view: Some(view),
            preview: Some(OrganizerPreview {
                review: None,
                allocation: OrganizerAllocation::None,
                choice: OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
                current_period: period,
                resolves_period: period + 1,
                available_hours: 16,
                required_hours: 12,
                replaces_standing_work: true,
                refusal: None,
                observations: vec![],
            }),
            ..OrganizerClient::default()
        }
    }

    #[test]
    fn opening_inquiry_discloses_missing_report_and_cost_before_confirmation() {
        let client = inquiry_client(0);
        let review = review(&client, false, false, false);
        assert!(review.contains("No period has closed yet"), "{review}");
        assert!(
            review.contains("still spends 12 organizer-hours"),
            "{review}"
        );
        assert!(review.contains("It happens in period 1"), "{review}");
        assert!(
            review.contains("Our neighborhood work waits this once"),
            "{review}"
        );
        let card = approach(
            client
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            client
                .preview
                .expect("the fixture client carries its preview")
                .choice,
        );
        assert!(card.contains("No period has closed yet"), "{card}");
    }

    /// The Director's ruling of 2026-12-09: a call's card states what it asks as a share of the rate and, where
    /// the world discloses the pay of the organization's own households, as money a period.
    #[test]
    fn a_calls_card_states_the_ask_in_percent_and_in_dollars_a_period() {
        use babylon_persistence::runtime_session::{OrganizerStrikeNotice, OrganizerStrikePay};

        let mut client = inquiry_client(5);
        let view = client.view.as_mut().expect("the fixture sets the view");
        view.strike = Some(OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: None,
        });
        for (steps, asked) in [
            (1, "Asked: 2.5% above the rate (1 step of pay)\n"),
            (4, "Asked: 10% above the rate (4 steps of pay)\n"),
            (8, "Asked: 20% above the rate (8 steps of pay)\n"),
        ] {
            let card = approach(
                view,
                OrganizerChoice::CallStrike {
                    asked_steps: steps,
                    workplace: None,
                },
            );
            assert!(card.contains(asked), "{card}");
            assert!(
                !card.contains("more a period"),
                "no pay is disclosed, so the card states no money: {card}"
            );
        }
        // The game's opening figures: $25.149973 an hour and 640 hours a period. A step is 250 basis points
        // of the rate, rounded down to the micro-unit, as the weighings count it.
        view.strike = Some(OrganizerStrikeNotice {
            call: None,
            pay: Some(OrganizerStrikePay {
                rate_micros_per_hour: 25_149_973,
                member_hours: 640,
            }),
            fund: None,
        });
        for (steps, asked) in [
            (
                1,
                "Asked: 2.5% above the rate (1 step of pay) · $402.40 more a period for your own households\n",
            ),
            (
                4,
                "Asked: 10% above the rate (4 steps of pay) · $1,610 more a period for your own households\n",
            ),
            (
                8,
                "Asked: 20% above the rate (8 steps of pay) · $3,219 more a period for your own households\n",
            ),
        ] {
            let card = approach(
                view,
                OrganizerChoice::CallStrike {
                    asked_steps: steps,
                    workplace: None,
                },
            );
            assert!(card.contains(asked), "{card}");
        }
        for (steps, name) in [
            (1, "Call a stoppage · ask 2.5%"),
            (4, "Call a stoppage · ask 10%"),
            (8, "Call a stoppage · ask 20%"),
        ] {
            assert_eq!(
                choice(OrganizerChoice::CallStrike {
                    asked_steps: steps,
                    workplace: None,
                }),
                name,
                "the card's name states the share its terms state"
            );
        }
        assert_eq!(
            choice(OrganizerChoice::CallStrike {
                asked_steps: 3,
                workplace: None,
            }),
            "Call a stoppage",
            "a call the workspace does not offer keeps the plain name"
        );
    }

    #[test]
    fn the_strike_cards_state_the_strike_fund_and_that_it_pays_the_people_out() {
        let mut client = inquiry_client(5);
        let view = client.view.clone().expect("the fixture value clones");
        let call = OrganizerChoice::CallStrike {
            asked_steps: 3,
            workplace: None,
        };
        let unfunded = client_approach(&client, &view, call);
        assert!(
            !unfunded.contains("Strike fund"),
            "with no account read, the card names no fund: {unfunded}"
        );
        client.collection = Some(
            babylon_persistence::runtime_session::OrganizerCollectionPreview {
                period: view.period,
                mandate_id: [8; 32],
                actor_id: view.actor_id,
                contributor_id: 1,
                contributor_label: "Fixture contributor".into(),
                source_hash: [16; 32],
                cash_consent: OrganizerGiftConsent::Accept,
                initial_cash_micros: 400_000,
                maximum_cash_micros: 400_000,
                protected_cash_floor_micros: 0,
                collection_hours: 2,
                organization_cash_micros: 1_250_000_000,
            },
        );
        let card = client_approach(&client, &view, call);
        assert!(
            card.contains(
                "Strike fund: $1,250 · pays your own households the pay they give up \
                 while it lasts"
            ),
            "{card}"
        );
        let standing = client_approach(&client, &view, OrganizerChoice::WithdrawStrike);
        assert!(
            standing.contains(
                "Strike fund: $1,250 · strike pay goes each period to your own \
                 households who are out"
            ),
            "{standing}"
        );
        client
            .collection
            .as_mut()
            .expect("the fixture set the preview")
            .organization_cash_micros = 0;
        let spent = client_approach(&client, &view, call);
        assert!(
            spent.contains("Strike fund: $0.00 · nobody is paid to stop"),
            "{spent}"
        );
        assert!(
            !client_approach(&client, &view, OrganizerChoice::Hold).contains("Strike fund"),
            "only the strike's own cards state the fund"
        );
        let mut view = view;
        view.strike = Some(
            babylon_persistence::runtime_session::OrganizerStrikeNotice {
                call: None,
                pay: Some(babylon_persistence::runtime_session::OrganizerStrikePay {
                    rate_micros_per_hour: 25_149_973,
                    member_hours: 640,
                }),
                fund: None,
            },
        );
        let weighed = client_approach(&client, &view, call);
        assert!(
            weighed.contains(
                "Strike fund: $0.00 · nobody is paid to stop · they give up $16,096 a \
                 period out"
            ),
            "beside the fund, the card states the pay a period out costs the organization's own \
             households: {weighed}"
        );
    }

    #[test]
    fn inquiry_names_the_completed_report_period_separately_from_resolution() {
        let client = inquiry_client(5);
        let review = review(&client, false, false, false);
        assert!(
            review.contains("We ask for their report on period 5"),
            "{review}"
        );
        assert!(review.contains("It happens in period 6"), "{review}");
        assert!(
            review.contains("They decide for themselves whether to take part"),
            "{review}"
        );
        let card = approach(
            client
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            client
                .preview
                .expect("the fixture client carries its preview")
                .choice,
        );
        assert!(
            card.contains("We ask for their report on period 5"),
            "{card}"
        );
        assert!(card.contains("Happens in period 6"), "{card}");
    }

    #[test]
    fn briefing_preserves_source_and_age_without_exposing_future_reports_or_ids() {
        let mut view = view();
        let mut report = OrganizerObservation {
            observation_id: [1; 32],
            actor_id: view.actor_id,
            subject_id: view.workplace_id,
            source_actor_id: view.workplace_partner_id,
            observed_period: 2,
            acquired_period: 3,
            receipt_id: Some([7; 32]),
            report: OrganizerReport::Work {
                performed_labor_hours: 160,
                output_kg: 320,
                previous_labor_hours: None,
                previous_output_kg: None,
            },
        };
        view.observations.push(report.clone());
        report.observed_period = 4;
        report.acquired_period = 5;
        report.report = OrganizerReport::Maintenance {
            enabled_batches: 999,
            consumed_batches: 888,
            expired_batches: 777,
        };
        view.observations.push(report);
        let text = situation(&view, view.workplace_id, 3);
        assert!(
            text.contains("Observed period 2 · historical report"),
            "{text}"
        );
        assert!(text.contains("Fixture workplace contacts"), "{text}");
        assert!(text.contains("inquiry · acquired period 3"), "{text}");
        assert!(text.contains("320 kg"), "{text}");
        assert!(!text.contains("999"), "{text}");
        assert!(!text.contains("source actor"), "{text}");
        assert!(!text.contains(&"07".repeat(32)), "{text}");
        assert!(situation(&view, view.workplace_id, 1).contains("Open Cited workplace Archive"));
    }

    #[test]
    fn aftermath_keeps_participation_separate_from_evidence_and_filters_history() {
        use babylon_persistence::runtime_session::OrganizerReceipt;

        let mut view = view();
        let mut receipt = OrganizerReceipt {
            receipt_id: [1; 32],
            commitment_id: Some([2; 32]),
            actor_id: view.actor_id,
            period: 1,
            choice: OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
            standing_work: false,
            outcome: OrganizerOutcome::EvidenceWithheld,
            hours_spent: 12,
            partner_actor_id: Some(view.workplace_partner_id),
            partner_response: OrganizerPartnerResponse::Participated,
            observation_ids: vec![],
            contact_product_id: None,
            time_use: vec![],
        };
        view.receipts.push(receipt.clone());
        receipt.period = 2;
        receipt.hours_spent = 8;
        receipt.choice = OrganizerChoice::Hold;
        receipt.standing_work = true;
        receipt.commitment_id = None;
        receipt.outcome = OrganizerOutcome::ContactCompleted;
        receipt.contact_product_id = Some([3; 32]);
        receipt.partner_actor_id = Some(view.neighborhood_partner_id);
        view.receipts.push(receipt.clone());
        receipt.actor_id = 999;
        receipt.period = 3;
        receipt.hours_spent = 99;
        view.receipts.push(receipt);

        let first = aftermath(&OrganizerClient::default(), &view, 1);
        assert!(
            first.starts_with("Ask about work and output: 12 organizer-hours."),
            "{first}"
        );
        assert!(
            first.contains("Fixture workplace contacts participated"),
            "{first}"
        );
        assert!(first.contains("We got no report"), "{first}");
        assert!(!first.contains("withheld"), "{first}");
        assert!(!first.contains("Contact recorded"), "{first}");
        let second = aftermath(&OrganizerClient::default(), &view, 2);
        assert!(
            second.starts_with("Your routine ran: 8 organizer-hours."),
            "{second}"
        );
        assert!(
            second.contains("We met, and our agreement can renew next period"),
            "{second}"
        );
        assert!(!second.contains("99 organizer-hours"), "{second}");
        let missing_current = aftermath(&OrganizerClient::default(), &view, 5);
        assert!(
            missing_current.contains("Archive"),
            "missing current receipts must route to Archive: {missing_current}"
        );
        assert!(
            !missing_current.contains("Contact recorded"),
            "a previous period's contact is not the current result: {missing_current}"
        );
        assert!(
            aftermath(&OrganizerClient::default(), &view, 0).contains("The game has just begun")
        );

        // An explicit Hold still performs standing work, but its origin is an accepted ruling.
        view.receipts[1].commitment_id = Some([4; 32]);
        assert!(aftermath(&OrganizerClient::default(), &view, 2)
            .starts_with("Keep current routine: 8 organizer-hours."));
    }

    #[test]
    fn held_history_does_not_reinterpret_current_communication_agreements() {
        let mut view = view();
        view.agreements = vec![OrganizerAgreement {
            actor_id: view.actor_id,
            partner_actor_id: view.workplace_partner_id,
            valid_from_period: 0,
            valid_through_period: 3,
            source_product_id: None,
        }];
        let mut client = OrganizerClient {
            view: Some(view),
            ..OrganizerClient::default()
        };
        // It was valid in held period 2, but this DTO describes committed period 5.
        let (_, expired) = inspector(&client, OrganizerInspector::Relationships, 2);
        assert!(expired.contains("CURRENT COMMUNICATION AGREEMENTS · committed period 5"));
        assert!(expired.contains("Held history is period 2"));
        assert!(expired.contains("OUTSIDE CURRENT PERIOD"));
        assert!(!expired.contains("IN SCOPE"));

        // Renewal replaces the mutable row; do not hide it using the older period.
        let agreement = &mut client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .agreements[0];
        agreement.valid_from_period = 4;
        agreement.valid_through_period = 6;
        agreement.source_product_id = Some([7; 32]);
        let (_, renewed) = inspector(&client, OrganizerInspector::Relationships, 2);
        assert!(renewed.contains("IN SCOPE AT CURRENT PERIOD"));
        assert!(renewed.contains("periods 4–6"));
        assert!(renewed.contains("current committed period"));
        let view = client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this read");
        view.standing.authorized = true;
        assert!(context(view).starts_with("Each period we visit "));
        view.standing.authorized = false;
        view.standing.paused_reason = Some(OrganizerPauseReason::Explicit);
        assert!(context(view).ends_with(" are paused, because we stopped them."));
    }

    #[test]
    fn report_provenance_distinguishes_opening_automatic_and_inquiry_sources() {
        let view = view();
        let mut item = OrganizerObservation {
            observation_id: [1; 32],
            actor_id: view.actor_id,
            subject_id: view.workplace_id,
            source_actor_id: view.workplace_partner_id,
            observed_period: 2,
            acquired_period: 2,
            receipt_id: None,
            report: OrganizerReport::ReducedWork {
                previous_labor_hours: 160,
                performed_labor_hours: 0,
            },
        };
        let automatic = observation(&view, &item, 5);
        assert!(automatic.contains("Automatic report"));
        assert!(automatic.contains("Source: Fixture workplace contacts"));
        assert!(!automatic.contains("source actor 92"));
        assert!(!automatic.contains("Captured initial report"));
        item.observed_period = 0;
        item.acquired_period = 0;
        assert!(observation(&view, &item, 5).contains("Captured initial report · period 0"));
        item.receipt_id = Some([7; 32]);
        assert!(observation(&view, &item, 5).contains("Received through your inquiry"));
        assert!(!observation(&view, &item, 5).contains(&"07".repeat(32)));
    }

    #[test]
    fn standing_controls_explain_their_resolving_effect_before_submission() {
        use babylon_persistence::runtime_session::OrganizerPreview;

        for (choice, hours, explanation) in [
            (OrganizerChoice::PauseStanding, 0, "until we start it again"),
            (OrganizerChoice::ResumeStanding, 8, "starts again now"),
            (OrganizerChoice::Hold, 0, "If it is paused, it stays paused"),
        ] {
            let client = OrganizerClient {
                view: Some(view()),
                preview: Some(OrganizerPreview {
                    review: None,
                    allocation: OrganizerAllocation::None,
                    choice,
                    current_period: 5,
                    resolves_period: 6,
                    available_hours: 16,
                    required_hours: hours,
                    replaces_standing_work: false,
                    refusal: None,
                    observations: vec![],
                }),
                ..OrganizerClient::default()
            };
            let text = review(&client, false, false, false);
            assert!(text.contains(explanation), "{text}");
            assert!(text.contains(&format!("Cost: {hours} of our 16 promised organizer-hours")));
            assert!(text.contains("It happens in period 6"));
            assert!(!text.contains("preserves the explicit standing-work authorization"));
        }
    }
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "`collection_dated_actual_refusal_is_actor_scoped_and_historical` keeps one authored boundary's fixture and assertions together"
    )]
    fn collection_dated_actual_refusal_is_actor_scoped_and_historical() {
        use babylon_practice_contract::{
            OrganizerCollectionFact, OrganizerCollectionOutcome, OrganizerCollectionResolution,
        };
        let mut client = aid_history_client();
        let view = client.view.clone().expect("the fixture value clones");
        let mut practice = client.aid_resolutions[0].practice.clone();
        practice.choice = OrganizerChoice::Collect;
        practice.outcome = OrganizerOutcome::CollectionRefused;
        practice.standing_work = false;
        practice.hours_spent = 0;
        let command = OrganizerCommand {
            meeting: babylon_persistence::runtime_session::OrganizerMeetingOrder::default(),
            allocation: OrganizerAllocation::Collection {
                target_cash_micros: 400_000,
            },
            campaign_id: [3; 16],
            actor_id: view.actor_id,
            authority_id: view.authority_id,
            expected_period: 2,
            content_digest: view.content_digest,
            resource_digest: view.resource_digest,
            nonce: [4; 16],
            choice: OrganizerChoice::Collect,
        };
        let row = OrganizerCollectionResolution {
            commitment: OrganizerCommitment {
                command,
                resolves_period: 3,
                commitment_id: [11; 32],
            },
            fact: OrganizerCollectionFact {
                period: 3,
                admitted_period: 2,
                original_commitment_id: [11; 32],
                command_nonce: [4; 16],
                mandate_id: [13; 32],
                source_hash: [16; 32],
                actor_id: view.actor_id,
                contributor_id: 1,
                household_principal_id: [17; 32],
                organization_account_id: [18; 32],
                labor_unit_id: [19; 32],
                requested_cash_micros: 400_000,
                collected_cash_micros: 0,
                performed_hours: 0,
                outcome: OrganizerCollectionOutcome::ProtectedConsumptionUnmet,
                transfer_ordinal: None,
                contribution_use_id: [0; 32],
            },
            practice,
        };
        client.collection_resolutions = vec![row.clone()];
        client
            .view
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .receipts
            .push(row.practice.clone());
        assert!(aftermath(
            &client,
            client
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            3
        )
        .contains("Household consumption is unmet"));
        assert!(!aftermath(
            &client,
            client
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            2
        )
        .contains("collected $0.00"));
        let text = collection_history(&client, &view, 3);
        assert!(text.contains("original admission 2; actual resolution 3"));
        assert!(text.contains("collected $0.00; 0 shared material hours"));
        assert!(text.contains("Household consumption is unmet"));
        assert!(text.contains("no standing fallback"));
        assert_eq!(collection_history(&client, &view, 2).len(), 0);
        client.collection_resolutions[0].practice.actor_id = view.actor_id + 1;
        assert_eq!(collection_history(&client, &view, 3).len(), 0);
        client.collection = Some(
            babylon_persistence::runtime_session::OrganizerCollectionPreview {
                period: view.period,
                mandate_id: [8; 32],
                actor_id: view.actor_id,
                contributor_id: 1,
                contributor_label: "Fixture contributor".into(),
                source_hash: [16; 32],
                cash_consent: OrganizerGiftConsent::Accept,
                initial_cash_micros: 400_000,
                maximum_cash_micros: 400_000,
                protected_cash_floor_micros: 0,
                collection_hours: 2,
                organization_cash_micros: 1_000_000,
            },
        );
        let card = client_approach(&client, &view, OrganizerChoice::Collect);
        assert!(card.contains("up to $0.40; 2 shared material hours"));
        assert!(card.contains("terms verified at period 3"));
        assert!(card.contains("Designed"));
        assert!(card.contains("mandatory protected needs"));
        assert!(card.contains("No cash or time is reserved"));
        assert!(!card.contains("household cash now"));
    }
    #[test]
    fn actual_partial_collection_appears_in_aftermath_and_actor_scoped_history() {
        // Captured from an actual shared-engine partial close; retain its exact
        // amount, actor, original command and shared material time evidence.
        let partial: OrganizerCollectionResolution = serde_json::from_str(include_str!(
            "../../tests/fixtures/organizer_partial_collection.json"
        ))
        .expect("the authored JSON matches the declared schema");
        let resolved_period = partial.fact.period;
        let mut partial_view = aid_history_client()
            .view
            .expect("the fixture client carries its view");
        partial_view.actor_id = partial.fact.actor_id;
        partial_view.period = resolved_period;
        partial_view.receipts = vec![partial.practice.clone()];
        let partially_collected = OrganizerClient {
            view: Some(partial_view.clone()),
            collection_resolutions: vec![partial],
            ..OrganizerClient::default()
        };
        let actual = aftermath(&partially_collected, &partial_view, resolved_period);
        assert!(actual.contains("collected $0.000004; 2 shared material hours"));
        assert!(actual.contains("Partially collected"));
        assert!(
            collection_history(&partially_collected, &partial_view, resolved_period)
                .contains("Partially collected")
        );
        assert_eq!(
            collection_history(&partially_collected, &partial_view, resolved_period - 1).len(),
            0
        );
    }

    #[test]
    fn large_reports_preserve_grouped_labor_and_output_units() {
        let text = report(&OrganizerReport::Work {
            performed_labor_hours: 1_234_567,
            output_kg: 9_876_543,
            previous_labor_hours: Some(1_000_000),
            previous_output_kg: Some(9_000_000),
        });
        for quantity in [
            "1,234,567 labor-hours",
            "9,876,543 kg",
            "1,000,000 labor-hours",
            "9,000,000 kg",
        ] {
            assert!(
                text.contains(quantity),
                "report retains exact grouped quantity {quantity}: {text}"
            );
        }
    }
}
