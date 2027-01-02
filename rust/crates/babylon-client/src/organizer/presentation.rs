//! Text projections over granted organizer records, never material ledger truth.
use babylon_kernel::currency::Currency;
use babylon_persistence::runtime_session::OrganizerAllocation;
use babylon_persistence::runtime_session::OrganizerBodyDisclosure;
use babylon_persistence::runtime_session::{
    OrganizerAidOption, OrganizerChoice, OrganizerCollectionOutcome, OrganizerCollectionResolution,
    OrganizerCommitment, OrganizerGiftConsent, OrganizerInquiry, OrganizerMaterialAidPreview,
    OrganizerObservation, OrganizerOutcome, OrganizerPartnerFacts, OrganizerPartnerResponse,
    OrganizerPauseReason, OrganizerPreview, OrganizerRefusal, OrganizerReport, OrganizerView,
};
use babylon_practice_contract::{OrganizerMemberHours, OrganizerStrikeTerms};
use std::fmt::Write as _;

use super::evidence::EvidenceMode;
use super::workspace::{DispatchPractice, PeriodDispatch};
use super::{OrganizerClient, OrganizerInspector};
use crate::class_graph::read::ClassGraphReading;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;

const REINFORCE_PURPOSE: &str = "We try to meet the people at the workplace, so that they share reports with us later. It gives households nothing.";
const REINFORCE_CONSEQUENCE: &str = "If we meet them, our agreement to share reports can renew later. The meeting itself brings no report.";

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
        super::workspace::AGITATE_IN_NEIGHBOURHOOD => "Agitate in the neighborhood",
        OrganizerChoice::Agitate { .. } => "Agitate nearby",
        OrganizerChoice::Engage(_) => "Meet them in the street",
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
        OrganizerChoice::Canvass { .. } => "Canvass the neighborhood",
        OrganizerChoice::SendMembers { to } => match to {
            OrganizerMemberHours::Doors => "Send the members to doors",
            OrganizerMemberHours::Workplaces => "Send the members back to work",
            OrganizerMemberHours::CommonLand => "Send the members to common land",
            OrganizerMemberHours::Care => "Send the members to look after people",
            OrganizerMemberHours::Strike(_) => "Send the members to a strike",
        },
        OrganizerChoice::SendToPrison { work: Some(_) } => "Send the members' hours to a prison",
        OrganizerChoice::SendToPrison { work: None } => "Bring the members back from the prison",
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
            "Fight a duel at the street with the cards we have loaded; the other side plays its own, at recorded odds."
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
            "Knock on the neighborhood's doors; the readiness agitation left there reaches more."
        }
        OrganizerChoice::SendMembers { .. } => {
            "Send the members' contact hours to doors in our district, to common land, to a strike at another workplace, or back to their own."
        }
        OrganizerChoice::SendToPrison { work: Some(_) } => {
            "Send the members' contact hours to the people held in one prison, or to their families."
        }
        OrganizerChoice::SendToPrison { work: None } => {
            "Bring the members' contact hours back to their workplaces."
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
        OrganizerRefusal::StalePeriod => "A period has passed. Look over the plan again.",
        OrganizerRefusal::ContentChanged | OrganizerRefusal::ResourceContractChanged => {
            "The rules of this game changed. Open it again, then look over the plan."
        }
        OrganizerRefusal::InsufficientCommittedTime => {
            "We do not have the hours for this."
        }
        OrganizerRefusal::CollectionUnavailable => {
            "There's nobody we can ask for money here."
        }
        OrganizerRefusal::CollectionCashRefused => {
            "This household has said no to giving money."
        }
        OrganizerRefusal::HearingUnavailable => "We can't invite anyone for the next period.",
        OrganizerRefusal::ReviewUnavailable => {
            "The county holds no review after the next period."
        }
        OrganizerRefusal::AidUnavailable => "There's nobody we can send help to here.",
        OrganizerRefusal::AidReceivingRefused => {
            "They haven't agreed to take this gift."
        }
        OrganizerRefusal::PendingAidConflict => "The last gift to them isn't settled yet, or is still on the road. We can't plan another one, even of money alone, until it is.",
        OrganizerRefusal::HouseholdTimeAlreadySpent => {
            "Those hours were already spent in an earlier period."
        }
        OrganizerRefusal::StandingWorkPaused => "Our routine is already paused.",
        OrganizerRefusal::StandingWorkAlreadyActive => "Our routine is already running.",
        OrganizerRefusal::InvalidCommand => {
            "We cannot do this in this game."
        }
        OrganizerRefusal::StrikeUnavailable => {
            "This game has no pay fight, so we can't call a strike."
        }
        OrganizerRefusal::StrikeAlreadyCalled => {
            "Our strike already stands there."
        }
        OrganizerRefusal::StrikeWorkplaceWithoutMembers => {
            "None of our members works there. We can only call a strike where we have members."
        }
        OrganizerRefusal::AidBrokenUp
        | OrganizerRefusal::OrganizerHurt
        | OrganizerRefusal::FactionOffTheStreet => super::militia::refusal_words(value),
        OrganizerRefusal::NoStrikeCalled => "There's no strike to call off.",
        OrganizerRefusal::TenantsUnavailable
        | OrganizerRefusal::NotACountyLandlord
        | OrganizerRefusal::NobodyBehind
        | OrganizerRefusal::NoDoorsToHold
        | OrganizerRefusal::NobodyToTakeIn
        | OrganizerRefusal::NoOrganizedTenants
        | OrganizerRefusal::RentStrikeStands
        | OrganizerRefusal::NoRentStrike => super::tenants::refusal_words(value),
        OrganizerRefusal::StrikeUnderContract => {
            "Our contract covers that workplace, so we can't call a strike there until it runs out."
        }
        OrganizerRefusal::OrganizeAtUnavailable => {
            "This game has no other workplaces in the county, so there's nowhere else to organize."
        }
        OrganizerRefusal::NotACountyWorkplace => {
            "That is not a workplace of our county where we may organize."
        }
        OrganizerRefusal::AgitationUnavailable => {
            "This game has no streets to agitate in."
        }
        OrganizerRefusal::EngagementUnavailable => {
            "We can't fight here: our cards have changed since, or there's no street to fight on."
        }
        OrganizerRefusal::ReadinessShort => {
            "People there aren't ready. Agitate more before you call this strike."
        }
        OrganizerRefusal::DoctrineUnavailable
        | OrganizerRefusal::DoctrineAlreadyHeld
        | OrganizerRefusal::DoctrineNotOpen
        | OrganizerRefusal::DoctrineRequirementMissing
        | OrganizerRefusal::DoctrineExcluded
        | OrganizerRefusal::DoctrineFundsShort
        | OrganizerRefusal::DoctrineLineMissing => doctrine_refusal(value),
        OrganizerRefusal::CampaignUnavailable
        | OrganizerRefusal::NoCampaign
        | OrganizerRefusal::CampaignStanding
        | OrganizerRefusal::PastFilingPeriod
        | OrganizerRefusal::PetitionShort
        | OrganizerRefusal::FilingFeeUncovered
        | OrganizerRefusal::NoMemberToName
        | OrganizerRefusal::CandidacyStands
        | OrganizerRefusal::NoSeat
        | OrganizerRefusal::PrisonWorkUnavailable => election_refusal(value),
    }
}

/// Why a line of doctrine cannot be taken up.
const fn doctrine_refusal(value: OrganizerRefusal) -> &'static str {
    match value {
        OrganizerRefusal::DoctrineUnavailable => "This game has no doctrine to take up.",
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
        _ => "This line can't be taken up now.",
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
        OrganizerRefusal::NoMemberToName => "We have no members for this yet.",
        OrganizerRefusal::CandidacyStands => "We already stand a candidate for this seat.",
        OrganizerRefusal::NoSeat => "We hold no seat to move a bill from.",
        OrganizerRefusal::PrisonWorkUnavailable => "This campaign's world holds no prison.",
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
            "The people there worked {} hours, down from {} the period before.", crate::observer_ui::grouped(*performed_labor_hours), crate::observer_ui::grouped(*previous_labor_hours)
        ),
        OrganizerReport::Work { performed_labor_hours, output_kg, previous_labor_hours, previous_output_kg } => {
            let mut text = format!("The people there worked {} hours and made {} kg.", crate::observer_ui::grouped(*performed_labor_hours), crate::observer_ui::grouped(*output_kg));
            if let Some(hours) = previous_labor_hours { let _ = write!(text, " The period before, they worked {} hours.", crate::observer_ui::grouped(*hours)); }
            if let Some(output) = previous_output_kg { let _ = write!(text, " They made {} kg then.", crate::observer_ui::grouped(*output)); } else { text.push_str(" Nobody told us what they made before."); }
            text
        },
        OrganizerReport::Maintenance { enabled_batches, consumed_batches, expired_batches } => format!(
            "Repairs covered {} batches of work there: {} were used and {} ran out unused. This is what the workplace says; whoever does the repairs keeps their own accounts.", crate::observer_ui::grouped(*enabled_batches), crate::observer_ui::grouped(*consumed_batches), crate::observer_ui::grouped(*expired_batches)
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
        "They share this with us"
    } else if item.receipt_id.is_some() {
        "We asked for it"
    } else if item.observed_period == 0 && item.acquired_period == 0 {
        "It's from before our first period"
    } else {
        "It came without our asking"
    }
}

pub(super) fn report_caption(item: &OrganizerObservation) -> String {
    format!("{} · {}", report_about(item), report_origin(item))
}

/// What a report is about, and when.
pub(super) fn report_about(item: &OrganizerObservation) -> String {
    let when = if item.observed_period == item.acquired_period {
        format!("period {}", item.observed_period)
    } else {
        format!(
            "seen in period {}, heard in period {}",
            item.observed_period, item.acquired_period
        )
    };
    format!(
        "{} · {when}",
        match &item.report {
            OrganizerReport::Partner { facts, .. } => super::partner_copy::headline(facts),
            other => report_kind(other).to_owned(),
        }
    )
}

pub(super) fn observation(
    view: &OrganizerView,
    item: &OrganizerObservation,
    current_period: u64,
) -> String {
    let when = if item.observed_period == item.acquired_period {
        format!("It's from period {}.", item.observed_period)
    } else {
        format!(
            "They saw it in period {}, and we heard in period {}.",
            item.observed_period, item.acquired_period
        )
    };
    let mut text = format!(
        "{}\n\nIt comes from {}. {when}\n{}.",
        report(&item.report),
        partner(view, item.source_actor_id),
        report_origin(item),
    );
    let of_others = matches!(item.report, OrganizerReport::Partner { .. })
        && item.subject_id != item.source_actor_id;
    if of_others {
        let _ = write!(text, "\nIt's about {}.", partner(view, item.subject_id));
    } else if !matches!(item.report, OrganizerReport::Partner { .. }) {
        let _ = write!(text, "\nIt's about {}.", view.workplace_label);
    }
    if let OrganizerReport::Partner { facts, .. } = &item.report {
        let prior = super::partner_copy::prior(view, item, current_period, facts);
        if let Some((r, previous)) = prior {
            let _ = write!(
                text,
                "\nBefore that, in period {}: {}",
                r.observed_period,
                super::partner_copy::detail(previous)
            );
        } else {
            text.push_str("\nWe have no earlier report to compare it with.");
        }
        text.push_str("\nThey tell us only what's named here. We don't know what else they buy, or what they do with a gift.");
    }
    if item.observed_period < current_period {
        text.push_str("\nThis is an old report. It says how things stood then.");
    }
    if item.receipt_id.is_some() {
        text.push_str("\nIt reached us because we asked. Asking changed nothing about the work.");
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
                format!("{} hadn't told us anything by period {period}.",partner(view,subject_id))
            } else if period == 0 {
                "No period has closed yet, so there is nothing for them to report. Asking now still costs the hours.".into()
            } else if period != view.period {
                "Open Cited workplace Archive for what we knew of it then.".into()
            } else if view.total_observation_count > 0 {
                "We have no report on the workplace for this period. Open Cited workplace Archive for the older ones.".into()
            } else {
                "We have no report on the workplace yet. We can ask for one, and they may say no.".into()
            }
        },
        |item| {
            let age = if item.observed_period == 0 && item.acquired_period == 0 {
                "from before our first period"
            } else if item.observed_period < period {
                "an old report"
            } else {
                "the newest there is"
            };
            format!(
                "{}\nSeen in period {}, {age}.\nIt comes from {}, and we heard in period {}. {}.",
                report(&item.report),
                item.observed_period,
                partner(view, item.source_actor_id),
                item.acquired_period,
                report_origin(item),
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

pub(super) fn organizer_hours(hours: u64) -> String {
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
            "Readiness in the neighborhood: {} of {cap}\n{workplace}",
            notice.neighbourhood_readiness
        )
    } else {
        format!("Next door to our own workplace\n{workplace}")
    };
    format!("{hours} organizer-hours\n{place}")
}

pub(super) fn practice_hours(view: &OrganizerView, choice: OrganizerChoice) -> u64 {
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
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::SendToPrison { .. } => 0,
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
pub(crate) fn asked_percent(asked_steps: u16) -> String {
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

/// Help we have decided on that has not settled yet.
fn aid_under_way(
    view: &OrganizerView,
    pending: &babylon_persistence::runtime_session::OrganizerAidPending,
) -> String {
    let kind = match pending.kind {
        babylon_persistence::runtime_session::OrganizerAidKind::Local => "local aid",
        babylon_persistence::runtime_session::OrganizerAidKind::Remote => "remote solidarity",
    };
    let progress = if view.period < pending.dispatch_period {
        "It hasn't left yet."
    } else if pending.kind == babylon_persistence::runtime_session::OrganizerAidKind::Remote {
        "It's on the road, and hasn't arrived yet."
    } else {
        "It isn't settled yet."
    };
    let response = pending.response.as_ref().map_or_else(
        || "Whether they work with us after it is up to them.".to_owned(),
        |r| {
            format!(
                "We asked them to work with us in period {}: {}. Food that comes later costs no more hours.",
                r.period,
                response(r.partner_response)
            )
        },
    );
    format!(
        "OUR HELP IS UNDER WAY · {kind}\nWe decided on it in period {}, and it leaves in period {}. {progress}\n\"What we've done\" shows what comes of it. We can't plan more {kind} until this is settled. {response}",
        pending.admitted_period, pending.dispatch_period
    )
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
    if let (OrganizerChoice::OrganizeAt { .. }, Some(uses)) =
        (choice, super::act_costs::beside_hours(view, choice))
    {
        return format!("{}\n{uses}", approach(view, choice));
    }
    if !matches!(
        choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    ) {
        return approach(view, choice);
    }
    let Some(preview) = client.aid_preview(choice) else {
        return "We don't know yet what we could send. Open this again in a moment.".into();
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
        return aid_under_way(view, pending);
    }
    let recipient = aid_recipient(view, preview);
    let mut text = recipient.map_or_else(
        || {
            "UNAVAILABLE · We don't know yet who this would go to. Open this again in a moment.\n"
                .into()
        },
        |option| {
            format!(
                "It goes to {}.\n{}\n",
                option.partner_label,
                super::partner_copy::aid_food_report(view, preview)
            )
        },
    );
    if let Some(period) = preview.period.checked_add(1) {
        let _ = writeln!(text, "It would leave in period {period}.");
    } else {
        text.push_str("The game ends before it could leave.\n");
    }
    let takes = match (preview.receiving_consent, preview.cash_receiving_consent) {
        (OrganizerGiftConsent::Accept, OrganizerGiftConsent::Accept) => {
            "They've said they'd take food and money."
        }
        (OrganizerGiftConsent::Accept, OrganizerGiftConsent::Refuse) => {
            "They've said they'd take food, but no money."
        }
        (OrganizerGiftConsent::Refuse, OrganizerGiftConsent::Accept) => {
            "They've said they'd take money, but no food."
        }
        (OrganizerGiftConsent::Refuse, OrganizerGiftConsent::Refuse) => {
            "They've said they'd take neither food nor money."
        }
    };
    let _ = writeln!(
        text,
        "{takes} Working with us after it is their own choice."
    );
    text.push_str(if view.standing.authorized {
        "Our neighborhood work waits this once."
    } else {
        "Our neighborhood routine stays paused."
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

/// Why a gift can't be told yet, or `None` where the cards over the plan tell it.
fn aid_missing(client: &OrganizerClient, choice: OrganizerChoice) -> Option<&'static str> {
    let told = client.view.as_ref().zip(client.aid_preview(choice));
    match told {
        None => {
            Some("UNAVAILABLE · We don't know yet what we could send. Open this again in a moment.")
        }
        Some((view, terms)) if aid_recipient(view, terms).is_none() => Some(
            "UNAVAILABLE · We don't know yet who this would go to. Open this again in a moment.",
        ),
        Some(_) => None,
    }
}

/// Whom we ask for money, how much, and what they said to it.
fn asking_words(who: &str, most: i128, hours: u64, consent: OrganizerGiftConsent) -> String {
    let answer = match consent {
        OrganizerGiftConsent::Accept => "They've agreed to give.",
        OrganizerGiftConsent::Refuse => "They've said they won't give.",
    };
    let who = who
        .strip_prefix("Members of ")
        .map_or_else(|| who.to_owned(), |group| format!("members of {group}"));
    format!(
        "We ask {who} for up to {}. It takes {}, spent with them. {answer}",
        crate::human_numbers::money(most),
        shared_hours(hours)
    )
}

/// "2 hours shared with them".
pub(super) fn shared_hours(hours: u64) -> String {
    if hours == 1 {
        "1 shared hour".into()
    } else {
        format!("{} shared hours", crate::observer_ui::grouped(hours))
    }
}

/// What a household sees to before it gives.
fn keeping_words(floor: i128) -> String {
    format!(
        "They keep at least {}, and see to their own needs, their stocks and their bills first. If something they paid for doesn't come, they keep the money they get back. If they can't pay for something they need, they give nothing. They may give less than we ask, for the same hours.",
        crate::human_numbers::money(floor)
    )
}

fn collection_review_terms(client: &OrganizerClient) -> String {
    let Some(terms) = client.collection_preview() else {
        return "We don't know yet what they could give. Open this again in a moment.".into();
    };
    let asking = asking_words(
        &terms.contributor_label,
        terms.maximum_cash_micros,
        terms.collection_hours,
        terms.cash_consent,
    );
    let keeping = keeping_words(terms.protected_cash_floor_micros);
    format!(
        "{asking}\n{keeping} We have {} now, and nothing is set aside until the period closes.",
        crate::human_numbers::money(terms.organization_cash_micros)
    )
}

/// "1 hour", or "8 hours".
pub(super) fn hour_count(hours: u64) -> String {
    if hours == 1 {
        "1 hour".into()
    } else {
        format!("{} hours", crate::observer_ui::grouped(hours))
    }
}

/// "1 parcel of food", or "4 parcels of food".
pub(super) fn parcels(count: u64) -> String {
    if count == 1 {
        "1 parcel of food".into()
    } else {
        format!("{} parcels of food", crate::observer_ui::grouped(count))
    }
}

/// Where the food in a gift stands.
pub(super) fn food_stands(
    status: babylon_persistence::runtime_session::OrganizerFoodDelivery,
) -> String {
    use babylon_persistence::runtime_session::OrganizerFoodDelivery;
    match status {
        OrganizerFoodDelivery::NotRequested => "We sent no food.".into(),
        OrganizerFoodDelivery::AwaitingDelivery => "The food is still on the road.".into(),
        OrganizerFoodDelivery::ReceivingRefused => "They turned the food away.".into(),
        OrganizerFoodDelivery::TerminalFailure => {
            "No food reached them, and none is on the road.".into()
        }
        OrganizerFoodDelivery::Granted { granted_quantity } => {
            format!("They got {}.", parcels(granted_quantity))
        }
    }
}

/// What became of the food in a gift.
fn food_we_sent(
    text: &mut String,
    row: &babylon_persistence::runtime_session::OrganizerAidResolution,
) {
    let _ = writeln!(text, "{}", food_stands(row.support.status));
    let postings = &row.support.material_postings;
    if postings.dispatched_quantity > 0 || postings.fulfillment_hours > 0 {
        let _ = writeln!(
            text,
            "In period {}, {} left us, and sending it took {} of the people who gave it.",
            row.support.period,
            parcels(postings.dispatched_quantity),
            hour_count(postings.fulfillment_hours)
        );
    }
    if postings.lost_quantity > 0 {
        let _ = writeln!(
            text,
            "{} got lost on the road in period {}.",
            parcels(postings.lost_quantity),
            row.support.period
        );
    }
}

fn aid_history(client: &OrganizerClient, period: u64) -> String {
    let mut text = String::new();
    for pending in &client.pending_aid {
        if client
            .view
            .as_ref()
            .is_some_and(|view| view.period == period)
            && pending.admitted_period <= period
        {
            let label = match pending.kind {
                babylon_persistence::runtime_session::OrganizerAidKind::Local => "Local aid",
                babylon_persistence::runtime_session::OrganizerAidKind::Remote => {
                    "Remote solidarity"
                }
            };
            if period < pending.dispatch_period {
                let _ = writeln!(
                    text,
                    "{label}: we decided on it in period {}. It leaves in period {}.",
                    pending.admitted_period, pending.dispatch_period
                );
            } else {
                let coordination = pending.response.as_ref().map_or_else(
                    || "We ask them to work with us once it arrives.".to_owned(),
                    |r| {
                        format!(
                            "We asked them to work with us in period {}: {}. We won't ask again when it arrives.",
                            r.period,
                            response(r.partner_response)
                        )
                    },
                );
                let _=writeln!(text,"{label}: we decided on it in period {}, it left in period {}, and it's still on the road. {coordination}",pending.admitted_period,pending.dispatch_period);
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
            "{}: we decided on it in period {}, it left in period {}, and this is how it stood in period {}.",
            match row.pending.kind {
                babylon_persistence::runtime_session::OrganizerAidKind::Local => "Local aid",
                babylon_persistence::runtime_session::OrganizerAidKind::Remote => {
                    "Remote solidarity"
                }
            },
            row.pending.admitted_period,
            row.pending.dispatch_period,
            row.practice.period
        );
        food_we_sent(&mut text, row);
        let _ = writeln!(text, "{}", super::developments::dispatch_line(row));
        if let Some(first) = super::developments::response_line(row) {
            let _ = writeln!(text, "{first}");
        }
        if row.practice.outcome == OrganizerOutcome::AidResponseRetained {
            let _=writeln!(text,"That's how it stood in period {}. Their answer from before stands, and it cost no more hours.",row.support.period);
            continue;
        }
        let _ = writeln!(
            text,
            "{}. We asked them to work with us: {}, for {}. What we gave stays theirs either way.",
            outcome(row.practice.outcome),
            response(row.practice.partner_response),
            organizer_hours(row.practice.hours_spent)
        );
    }
    if !text.is_empty() {
        text.insert_str(0, "\nTHE HELP WE GAVE\n");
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
        OrganizerChoice::Engage(engagement) => format!("{hours} organizer-hours\n{} · against {}\n{}\n{displacement}\nHappens in period {resolves}", super::contact::site_name(view, engagement.site), super::militia::who_is_met(view, &engagement), super::contact::hand_line(&engagement)),
        OrganizerChoice::DeclareDoctrine { .. } => format!("{}{}\n{displacement}\nHappens in period {resolves}", super::doctrine::declaration_terms(choice), super::doctrine::study_terms(view, choice).map(|terms| format!("\n{terms}")).unwrap_or_default()),
        OrganizerChoice::DeclareCampaign { .. } | OrganizerChoice::FileCandidacy { .. } | OrganizerChoice::Canvass { .. } | OrganizerChoice::MoveBill { .. } => format!("{hours} organizer-hours\n{displacement}\nHappens in period {resolves}"),
        OrganizerChoice::SendToPrison { .. } => format!("A standing order; no organizer-hours{}\nHappens in period {resolves}", super::prisons::order_ended(view, choice)),
        OrganizerChoice::SendMembers { to: to @ OrganizerMemberHours::Strike(place) } => format!("A standing order; no organizer-hours\nAt {}\n{}{}\nIt ends with the strike there\nHappens in period {resolves}", super::strike_sites::place_name(view, place), super::land::order_words(to), super::prisons::order_ended(view, choice)),
        OrganizerChoice::SendMembers { to } => format!("A standing order; no organizer-hours\n{}{}\nHappens in period {resolves}", super::land::order_words(to), super::prisons::order_ended(view, choice)),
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
        OrganizerChoice::WithdrawStrike => format!("{hours} organizer-hours\nCall off the strike at {}\nWhoever stopped goes back\nHappens in period {resolves}", super::strike_sites::standing_places(view)),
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
        "Period {} · our plan\n{}",
        first.receipt.period,
        choice(first.receipt.choice)
    );
    for row in rows {
        let receipt = row.receipt;
        let stage = match receipt.outcome {
            OrganizerOutcome::AidScheduled => "We decided",
            OrganizerOutcome::AidAwaitingSupport => "On its way",
            OrganizerOutcome::AidResponseRetained => "Already answered",
            OrganizerOutcome::AidPracticeCompleted
            | OrganizerOutcome::AidPracticeUncompleted
            | OrganizerOutcome::InsufficientTime => "Their answer",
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
                .map_or("The people we helped", |partner| partner.label);
            let _ = write!(
                text,
                "\nIt took {}. {participant}: {}",
                organizer_hours(receipt.hours_spent),
                response(receipt.partner_response)
            );
        }
        if let Some(resolution) = row.aid {
            if receipt.outcome == OrganizerOutcome::AidResponseRetained {
                if let Some(prior) = &resolution.pending.response {
                    let _ = write!(
                        text,
                        "\nIn period {} we asked them to work with us: {}. It took {} then, and none since.",
                        prior.period,
                        response(prior.partner_response),
                        organizer_hours(prior.hours_spent)
                    );
                }
            }
            let material = super::developments::material_support(resolution, receipt.period);
            if !material.is_empty() {
                let _ = write!(text, "\nWhat we sent, and what arrived\n{material}");
            }
        }
    }
    text
}

/// "1 report", "3 reports".
fn report_count(count: usize) -> String {
    counted(count, "report")
}

fn counted(count: usize, thing: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!(
        "{} {thing}{plural}",
        crate::observer_ui::grouped(u64::try_from(count).unwrap_or(u64::MAX))
    )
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
        "Our routine ran"
    } else {
        row.did.as_str()
    };
    match receipt.choice {
        OrganizerChoice::InviteToHearing(_) => {
            return format!(
                "{did}: {}. Wayne hearing has who came and what was said.",
                outcome(receipt.outcome)
            )
        }
        OrganizerChoice::ReviewContact(_) => {
            return format!("{did}: {}", outcome(receipt.outcome));
        }
        OrganizerChoice::Collect => {
            return row.collection.map_or_else(
                || "We asked for money. Our Archive has what they gave.".to_owned(),
                |row| format!("{did}: {}", collection_result(row)),
            )
        }
        OrganizerChoice::OrganizeAt { .. } => {
            if let Some(invited) = row.invited {
                return format!(
                    "{did}: {}. {}",
                    organizer_hours(receipt.hours_spent),
                    super::meeting_news::organized(invited)
                );
            }
        }
        _ => {}
    }
    let took_part = row.partner.map_or_else(String::new, |partner| {
        let answered = response(receipt.partner_response);
        format!(" {}: {answered}.", partner.label)
    });
    format!(
        "{did}: {}.{took_part} {}.",
        organizer_hours(receipt.hours_spent),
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
        "THE PLAN IS SET · it plays out in period {}\n{}",
        commitment.resolves_period,
        choice(commitment.command.choice)
    );
    if let Some(missing) = aid_missing(client, commitment.command.choice) {
        let _ = write!(text, "\n{missing}");
    }
    text.push_str("\nAdvance plays the period out.");
    text
}

fn accepted_collection_review(
    client: &OrganizerClient,
    commitment: &OrganizerCommitment,
) -> String {
    let terms = client.collection_preview().map_or_else(
        || "We ask for money".into(),
        |m| {
            format!(
                "{} · up to {} · {}",
                m.contributor_label,
                crate::human_numbers::money(m.maximum_cash_micros),
                shared_hours(m.collection_hours)
            )
        },
    );
    let routine =
        client
            .view
            .as_ref()
            .map_or("We don't know yet what our routine will do.", |view| {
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
    format!("SET FOR PERIOD {}\nWe ask for {selected}.\n{terms}. They keep what they need to live on.\n{routine} After Advance we'll know whether they gave all of it, some or nothing. Giving help with it is a plan of its own.", commitment.resolves_period)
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
    let at_the_meeting = super::members_hours::plan_line(client)
        .map_or_else(String::new, |line| format!("\n{line}"));
    if let Some(commitment) = &client.commitment {
        return accepted_review(client, commitment) + &at_the_meeting;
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
            "{}\nLook over the plan, then confirm it. {advance}{at_the_meeting}",
            choice_at(client.view.as_ref(), client.choice())
        );
    };
    preview_review(client, preview) + &at_the_meeting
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
                "\n{} in period {}: {} for this period's work, {}, {} finished and {}.",
                view.organization_label,
                view.period,
                organizer_hours(view.available_hours),
                counted(view.agreements.len(), "agreement"),
                counted(
                    usize::try_from(view.total_receipt_count).unwrap_or(usize::MAX),
                    "plan"
                ),
                report_count(usize::try_from(view.total_observation_count).unwrap_or(usize::MAX))
            );
        }
        None => text.push_str("\nThe organization's last reading is not loaded."),
    }
    text.push_str(
        "\nOpen the closing report to read what our work changed, or start another campaign from Menu.",
    );
    text
}

/// Whether the plan is a gift, whose cards say what it is and what comes after (`aid_cards`).
const fn gives_help(choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
    )
}

/// The hours of an act, with what it uses up beside them and what it leaves out.
fn review_cost(view: Option<&OrganizerView>, preview: &OrganizerPreview) -> String {
    let hours = cost(
        preview.choice,
        preview.required_hours,
        preview.available_hours,
    );
    let mut text = format!("Cost: {hours}");
    let Some(view) = view else {
        return text;
    };
    if let Some(uses) = super::act_costs::beside_hours(view, preview.choice) {
        let _ = write!(text, ". {uses}");
    }
    if let Some(lacks) = super::act_costs::without_a_demand(view, preview.choice) {
        let _ = write!(text, "\n{lacks}");
    }
    text
}

fn preview_review(client: &OrganizerClient, preview: &OrganizerPreview) -> String {
    let mut text = choice_at(client.view.as_ref(), preview.choice);
    if let OrganizerAllocation::Collection { target_cash_micros } = preview.allocation {
        let _ = write!(
            text,
            "\nWe ask for {}.",
            crate::human_numbers::money(target_cash_micros)
        );
    }
    let gift = gives_help(preview.choice);
    if let Some(view) = client.view.as_ref().filter(|_| !gift) {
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
                    "\nThe hearing is for {}.\nWe invite {}.\nIt's in period {}, and the county looks at it again in period {}.\nInviting them takes {} of our {} hours. Each group that comes gives {} hours of its own. A hearing hands out no help itself.",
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
            if let Some(missing) = aid_missing(client, preview.choice) {
                let _ = write!(text, "\n{missing}");
            }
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
            let _ = write!(text, "\n{}", review_cost(client.view.as_ref(), preview));
        }
    }
    if gift {
        text.push_str(
            "\nNothing is set aside yet: no money, no food, no room on the road and no hours.",
        );
    } else {
        let _ = write!(text, "\n{}", preview_routine(preview));
    }
    if preview.choice == OrganizerChoice::Reinforce {
        let _ = write!(text, "\n{REINFORCE_CONSEQUENCE}");
        if client
            .view
            .as_ref()
            .is_some_and(|view| view.public_workplace_contact)
        {
            text.push_str(
                "\nIf we meet them, the workplace page says so. Confirm alone changes nothing.",
            );
        }
    }
    append_preview_result(&mut text, client, preview);
    text
}

fn preview_routine(preview: &OrganizerPreview) -> &'static str {
    match preview.choice {
        OrganizerChoice::Collect | OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
            if matches!(
                preview.refusal,
                Some(OrganizerRefusal::WrongCampaign | OrganizerRefusal::WrongAuthority)
            ) =>
        {
            "We don't know yet what our routine will do."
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
        | OrganizerChoice::SendMembers { .. }
        | OrganizerChoice::SendToPrison { .. } => "Our routine goes on as it is.",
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
            text.push_str("\nNothing is taken yet. After Advance we'll know what they gave.");
        } else if !matches!(
            preview.choice,
            OrganizerChoice::PauseStanding
                | OrganizerChoice::LocalAid
                | OrganizerChoice::RemoteAid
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
            "\nIt would happen in period {}, but we can't confirm it as it stands.",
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
            "They gave. The money can pay for help we give later"
        }
        OrganizerOutcome::CollectionRefused => {
            "They said no, and our routine didn't run in its place"
        }
        OrganizerOutcome::EvidenceObtained => "We got a report",
        OrganizerOutcome::EvidenceWithheld => "We got no report",
        OrganizerOutcome::ContactCompleted => "We met",
        OrganizerOutcome::ContactUncompleted => "We did not reach them",
        OrganizerOutcome::AidScheduled => "We decided to help, and it hasn't left yet",
        OrganizerOutcome::AidAwaitingSupport => "Our help is still on the road",
        OrganizerOutcome::NoQualifyingSupport => "Nothing we sent was enough to work together on",
        OrganizerOutcome::AidResponseRetained => "Their answer from before stands",
        OrganizerOutcome::AidPracticeCompleted => {
            "We worked together after we helped"
        }
        OrganizerOutcome::AidPracticeUncompleted => {
            "We didn't work together after we helped"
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
            "We know the workplace now. Its card in Where to organize says whether a call there can win"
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
        OrganizerOutcome::NoAuthorizedPractice => "We did nothing this period",
    }
}

pub(super) fn response(value: OrganizerPartnerResponse) -> &'static str {
    match value {
        OrganizerPartnerResponse::Participated => "they took part",
        OrganizerPartnerResponse::Refused => "they said no",
        OrganizerPartnerResponse::NoResponse => "they didn't answer, which isn't a yes",
        OrganizerPartnerResponse::UnableToParticipate => "they couldn't",
        OrganizerPartnerResponse::NotRequested => "we didn't ask",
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
            // The report's first line says what it tells; the title says who tells it.
            let title = match &item.report {
                OrganizerReport::Partner { .. } => partner(view, item.source_actor_id),
                other => report_kind(other),
            };
            format!("{title} · {} of {}", index, ids.len())
        },
    );
    let mut text = item.map_or_else(|| {
        if id.is_some() && saved {
            "You can't read this saved report from the period you're looking at. Pick another, or open the Archive. It stays in your notes.".into()
        } else if id.is_some() {
            "You can't read this report from the period you're looking at. Pick another, or open the Archive.".into()
        } else if saved {
            "You haven't saved any reports. Open Evidence and keep one in your notes.".into()
        } else if period != view.period {
            "Pick a group or a workplace to read its Archive up to this period.".into()
        } else {
            "We have no reports yet.".into()
        }
    }, |item| observation(view, item, period));
    if item.is_some_and(|r| !matches!(r.report, OrganizerReport::Partner { .. }))
        || client.evidence.mode == EvidenceMode::Subject(view.workplace_id)
    {
        text.push_str("\n\nWhat it leaves out: whether help arrived, what households ate, and who took part. It doesn't show us the business's own books either.");
    }
    if let EvidenceMode::Subject(id) = client.evidence.mode {
        let subject = if id == view.workplace_id {
            &view.workplace_label
        } else {
            partner(view, id)
        };
        let _ = write!(
            text,
            "\n{subject}: we have {} as of period {period}.",
            report_count(client.evidence_ids(period).len())
        );
    } else if period == view.period {
        let had = usize::try_from(view.total_observation_count).unwrap_or(usize::MAX);
        if had > view.observations.len() {
            let _ = write!(text, "\nThis list has the newest {} of the {} we've had up to period {}. The rest are in the Archive.", view.observations.len(), report_count(had), view.period);
        }
    } else {
        text.push_str("\nThe Archive has each group's and workplace's reports up to this period.");
    }
    if saved {
        text.push_str("\n\nThis is your notebook as it is today, not as it was in that period.");
    }
    if let Some(id) = id {
        text.push_str(
            match (client.evidence_is_saved(id), period == view.period) {
                (true, true) => "\n\nIt's in your notes.",
                (false, true) => "\n\nIt isn't in your notes.",
                (true, false) => "\n\nIt's in your notes today.",
                (false, false) => "\n\nIt isn't in your notes today.",
            },
        );
    }
    text.push_str(" Your notes are only for you: they change nothing in the game.");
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
        OrganizerInspector::StrikeOver => super::strike_over::TITLE,
        OrganizerInspector::CountyVote => super::county_vote::TITLE,
        OrganizerInspector::Abroad => super::abroad::TITLE,
        OrganizerInspector::Empire => super::empire::TITLE,
        OrganizerInspector::Prisons => super::prisons::TITLE,
        OrganizerInspector::PrisonRoll => super::prisons::ROLL_TITLE,
        OrganizerInspector::Land => super::land::TITLE,
        OrganizerInspector::Contradictions => super::contradictions::TITLE,
        OrganizerInspector::Nations => super::nations::TITLE,
        OrganizerInspector::StrikeSites => super::strike_sites::TITLE,
        OrganizerInspector::OrganizeSites => super::organize_sites::TITLE,
        OrganizerInspector::Tenants => super::tenants::TITLE,
        OrganizerInspector::OffTheBooks => super::off_the_books::TITLE,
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

/// Who we have an agreement with, and how long each runs.
fn agreements(view: &OrganizerView, period: u64) -> String {
    let mut text = format!("WHO WE HAVE AN AGREEMENT WITH · period {}\nAn agreement lets us meet and share reports. It doesn't put us in charge of them, and it doesn't make everyone there a member.\n\n", view.period);
    if period != view.period {
        let _ = writeln!(text, "You're looking at period {period}. These are the agreements as they stand now, in period {}.\n", view.period);
    }
    for agreement in &view.agreements {
        let active = agreement.valid_from_period <= view.period
            && view.period <= agreement.valid_through_period;
        let _ = writeln!(
            text,
            "{}\n{} · periods {}–{}\n{}\n",
            partner(view, agreement.partner_actor_id),
            if active {
                "In force now"
            } else {
                "Not in force now"
            },
            agreement.valid_from_period,
            agreement.valid_through_period,
            if agreement.source_product_id.is_some() {
                "We renewed it by meeting them."
            } else {
                "We had it when the game opened."
            }
        );
    }
    text
}

/// The title and body of the inspector `open` for the period.
pub(super) fn inspector(
    client: &OrganizerClient,
    open: OrganizerInspector,
    period: u64,
) -> (String, String) {
    let Some(view) = &client.view else {
        return ("Organization".into(), "The game is still opening.".into());
    };
    match open {
        OrganizerInspector::CountyLedger
        | OrganizerInspector::CountyRoster
        | OrganizerInspector::CountySession
        | OrganizerInspector::FoodRun => super::county::inspector(client, open, period),
        OrganizerInspector::Evidence => evidence_inspector(client, view, period),
        OrganizerInspector::Relationships => (
            "Relationships and cooperation".into(),
            agreements(view, period),
        ),
        OrganizerInspector::Direction => ("Our routine".into(), whose_hours(view, period)),
        OrganizerInspector::Receipts => {
            let visible = view
                .receipts
                .iter()
                .filter(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
                .count();
            let mut text = if period == view.period {
                if u32::try_from(visible).is_ok_and(|shown| view.total_receipt_count <= shown) {
                    "WHAT WE'VE DONE\n\n".into()
                } else {
                    format!("WHAT WE'VE DONE\nThe newest {visible} of {} up to period {}. The rest are in our Archive.\n\n", view.total_receipt_count, view.period)
                }
            } else {
                "WHAT WE'VE DONE\nOur Archive has the rest up to this period.\n\n".into()
            };
            let visible_receipts = view
                .receipts
                .iter()
                .filter(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
                .rev();
            for receipt in visible_receipts {
                let _ = writeln!(
                    text,
                    "PERIOD {} · {}\n{}. It took {}, and {}.\n{}{}\n",
                    receipt.period,
                    if receipt.standing_work {
                        "Our routine"
                    } else {
                        choice(receipt.choice)
                    },
                    outcome(receipt.outcome),
                    organizer_hours(receipt.hours_spent),
                    response(receipt.partner_response),
                    match receipt.observation_ids.len() {
                        0 => "No report came of it.".to_owned(),
                        count => format!("It brought us {}.", report_count(count)),
                    },
                    if receipt.contact_product_id.is_some() {
                        " We met, so our agreement can renew."
                    } else {
                        ""
                    }
                );
            }
            if period == view.period
                && !view
                    .receipts
                    .iter()
                    .any(|receipt| receipt.period <= period && receipt.actor_id == view.actor_id)
            {
                text.push_str(if view.total_receipt_count > 0 && period > 0 {
                    "Our Archive has what we did by this period."
                } else {
                    "We hadn't finished anything by this period."
                });
            }
            text.push_str(&aid_history(client, period));
            text.push_str(&collection_history(client, view, period));
            text.push_str(&encounter_history(client, view, period));
            ("What we've done, and what came of it".into(), text)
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
        return "We don't know yet what they could give. Open this again in a moment.".into();
    };
    let Some(resolves) = view.period.checked_add(1) else {
        return "The game ends before they could answer.".into();
    };
    let displacement = if view.standing.authorized {
        format!(
            "It takes the place of our visit to the neighborhood group, which costs {}.",
            organizer_hours(view.contact_hours)
        )
    } else {
        "Our visits to the neighborhood group are paused, so nothing waits for it.".into()
    };
    let asking = asking_words(
        &m.contributor_label,
        m.maximum_cash_micros,
        m.collection_hours,
        m.cash_consent,
    );
    let keeping = keeping_words(m.protected_cash_floor_micros);
    format!(
        "{asking}\n{keeping}\nIt happens in period {resolves}. {displacement} Nothing is set aside until then. We have {} now.\nThe money can pay for help we give later. It doesn't make them members, or bind them to agree with us. These terms are the game's own design, as they stand in period {}.",
        crate::human_numbers::money(m.organization_cash_micros),
        m.period
    )
}

fn collection_outcome(outcome: OrganizerCollectionOutcome) -> &'static str {
    match outcome {
        OrganizerCollectionOutcome::Collected => "They gave all we asked for.",
        OrganizerCollectionOutcome::PartiallyCollected => "They gave part of it.",
        OrganizerCollectionOutcome::CashConsentRefused => "They said no.",
        OrganizerCollectionOutcome::ProtectedConsumptionUnmet => {
            "They couldn't get all they need themselves, so they gave nothing."
        }
        OrganizerCollectionOutcome::ProtectedServiceUnmet => {
            "They couldn't pay for all the services they need, so they gave nothing."
        }
        OrganizerCollectionOutcome::ProtectedClosingStockUnmet => {
            "They had too little put by at home, so they gave nothing."
        }
        OrganizerCollectionOutcome::DuePaymentUnmet => {
            "They had bills they couldn't pay, so they gave nothing."
        }
        OrganizerCollectionOutcome::InsufficientCash => {
            "They had no money to spare beyond what they keep."
        }
        OrganizerCollectionOutcome::InsufficientContributionTime => "They didn't have the time.",
    }
}

pub(super) fn collection_result(row: &OrganizerCollectionResolution) -> String {
    format!(
        "We asked for {} and got {}, for {}. {} The money can pay for help we give later. It doesn't make them members, or bind them to agree with us.",
        crate::human_numbers::money(row.fact.requested_cash_micros),
        crate::human_numbers::money(row.fact.collected_cash_micros),
        shared_hours(row.fact.performed_hours),
        collection_outcome(row.fact.outcome)
    )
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
            "We decided to ask in period {}, and this came of it in period {}. {}",
            row.fact.admitted_period,
            row.fact.period,
            collection_result(row)
        );
    }
    text
}

/// The notice of the hearing of the viewed period.
fn hearing_text(client: &OrganizerClient, session: &ObserverSession) -> String {
    let historical = session.viewed_tick != session.durable_tick;
    client.view.as_ref().map_or_else(String::new, |view| {
        if super::hearing::has_entry(client, session) {
            super::hearing::notice(view, session.viewed_tick, !historical)
        } else {
            "No hearing record is available for this period.".into()
        }
    })
}

/// The reading of what we do and whom we organize, for an inspector that has one of its own.
fn own_work_reading(
    client: &OrganizerClient,
    open: OrganizerInspector,
    session: &ObserverSession,
    (view_shown, god_mode): (Perspective, GodMode),
    classes: Option<&ClassGraphReading>,
) -> Option<String> {
    Some(match open {
        OrganizerInspector::Meeting => super::meeting::reading(client, session, god_mode),
        OrganizerInspector::Events => super::events::reading(client, session, god_mode),
        OrganizerInspector::ClosingReport => {
            super::closing_report::reading(client, session, classes)
        }
        OrganizerInspector::StrikeFund => super::strike_fund::reading(client, session),
        OrganizerInspector::StrikeOver => super::strike_over::reading(client, session),
        OrganizerInspector::StrikeSites => {
            super::strike_sites::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Tenants => super::tenants::reading(client, session),
        OrganizerInspector::OrganizeSites => {
            super::organize_sites::reading(client, session, view_shown, god_mode)
        }
        _ => return None,
    })
}

/// The reading of the State, the county and the wider world, for an inspector that has one of its own.
fn wider_reading(
    client: &OrganizerClient,
    open: OrganizerInspector,
    session: &ObserverSession,
    (view_shown, god_mode): (Perspective, GodMode),
    classes: Option<&ClassGraphReading>,
) -> Option<String> {
    Some(match open {
        OrganizerInspector::CountyVote => super::county_vote::reading(client, session),
        OrganizerInspector::Land => super::land::reading(client, session),
        OrganizerInspector::OffTheBooks => super::off_the_books::reading(client, session),
        OrganizerInspector::Abroad => super::abroad::reading(client, session, classes),
        OrganizerInspector::Empire => super::empire::reading(client, session),
        OrganizerInspector::Prisons => super::prisons::reading(client, session),
        OrganizerInspector::PrisonRoll => {
            super::prisons::roll(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Contradictions => {
            super::contradictions::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Nations => super::nations::reading(client, session),
        OrganizerInspector::Detention => super::detention::reading(client, session),
        OrganizerInspector::Doctrine => {
            super::doctrine::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Campaign => {
            super::campaign::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Government => {
            super::government::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Election => {
            super::election_notice::reading(client, session, view_shown, god_mode)
        }
        OrganizerInspector::Contact => super::contact::reading(client, session),
        OrganizerInspector::Hearing => hearing_text(client, session),
        _ => return None,
    })
}

/// Under the map of our ties: that there may be more members, where the period names only some.
fn more_of_us(client: &OrganizerClient, session: &ObserverSession) -> &'static str {
    match client.body_for(session) {
        Some((OrganizerBodyDisclosure::Partial(_), scope))
            if scope.period == session.viewed_tick =>
        {
            "\nWHO WE ARE\nThe map of our ties shows the members we know of. There may be more."
        }
        _ => "",
    }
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
    let reading = own_work_reading(client, open, session, (view_shown, god_mode), classes)
        .or_else(|| wider_reading(client, open, session, (view_shown, god_mode), classes));
    if let Some(reading) = reading {
        inspector_body = reading;
    }
    if open == OrganizerInspector::Relationships {
        inspector_body.push_str(more_of_us(client, session));
    }
    (inspector_title, inspector_body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_persistence::runtime_session::OrganizerAidFunding;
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
            "This game has no streets to agitate in."
        );
        assert_eq!(
            refusal(OrganizerRefusal::ReadinessShort),
            "People there aren't ready. Agitate more before you call this strike."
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
            "Agitate in the neighborhood"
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
            "Agitate in the neighborhood"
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
                "2 organizer-hours\nReadiness in the neighborhood: 4 of 16\nReadiness at the workplace: 7 of 16 · "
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
                "Agitate · Project power / Population\nAgitate in the neighborhood",
            ),
            (
                OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
                "Organize · Project power / Population\nInvite on equal terms",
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
        assert!(text.contains("Our Archive has the rest up to this period"));
        assert!(!text.contains("We hadn't finished anything"));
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
        assert!(!earlier.contains("Remote solidarity: we decided"));
        assert!(!earlier.contains("It leaves in period"));
        let (_, admitted) = inspector(&client, OrganizerInspector::Receipts, 2);
        assert!(!admitted.contains("Remote solidarity: we decided"));
        assert!(!admitted.contains("It leaves in period"));
        assert!(!admitted.contains("still on the road"));
        let (_, dispatched) = inspector(&client, OrganizerInspector::Receipts, 3);
        assert!(!dispatched.contains("Remote solidarity: we decided"));
        assert!(!dispatched.contains("still on the road"));
        let (_, live) = inspector(&client, OrganizerInspector::Receipts, 5);
        assert!(live.contains("Remote solidarity: we decided on it in period 2, it left in period 3, and it's still on the road"));
        assert!(!dispatched.contains("It leaves in period"));
        assert!(!dispatched.contains("They got "));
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
            text.contains("They turned the money away.")
                && text.contains("1 parcel of food got lost on the road in period 3")
        );
        client.aid_resolutions[0].support.cash_status =
            babylon_persistence::runtime_session::OrganizerAidCashStatus::Unfunded;
        client.aid_resolutions[0].pending.dispatch_support =
            client.aid_resolutions[0].support.clone();
        assert!(aid_history(&client, period)
            .contains("They got no money, because we didn't have it when it was due."));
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
        assert!(text.contains("They got $37.00 in money."), "{text}");
        assert!(
            text.contains("1 parcel of food got lost on the road in period 5")
                && text.contains("In period 3 we asked them to work with us")
                && text.contains("it cost no more hours"),
            "{text}"
        );
        assert!(
            !text.contains("37000000") && !text.contains("got no money"),
            "{text}"
        );
        let now = super::super::developments::current_support(&client.aid_resolutions, 5);
        assert!(
            now.contains("lost on the road in period 5")
                && !now.contains("$37")
                && !now.contains("we asked them"),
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
            copy.contains("Already answered")
                && copy.contains("In period 3 we asked them to work with us")
                && copy.contains("It took 3 organizer-hours then, and none since."),
            "{copy}"
        );
        assert!(
            !copy.contains("Their answer ·") && !copy.contains("It took 3 organizer-hours. "),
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
            local.contains("Local aid: we decided on it in period 2, it left in period 3, and this is how it stood in period 3."),
            "{local}"
        );
        assert!(local.contains("They got 4 parcels of food."), "{local}");
        assert!(
            !local.contains("recipient consumption") && !local.contains("consumption credit"),
            "{local}"
        );
        assert!(
            local.contains("In period 3, 4 parcels of food left us, and sending it took 8 hours"),
            "{local}"
        );
        assert!(local.contains("They got $0.000012 in money."), "{local}");
        assert!(
            !local.contains("reserved") && !local.contains("refunded"),
            "{local}"
        );
        assert!(
            local.contains("they said no, for 3 organizer-hours"),
            "{local}"
        );
        assert!(
            local.contains("What we gave stays theirs either way"),
            "{local}"
        );
        assert!(!local.contains("8 organizer-hours"), "{local}");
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
            dispatched.contains("The food is still on the road."),
            "{dispatched}"
        );
        assert!(
            dispatched.contains("sending it took 8 hours"),
            "{dispatched}"
        );
        assert!(
            dispatched.contains("They got no money, because we didn't have it when it was due."),
            "{dispatched}"
        );
        assert!(dispatched.contains("for 0 organizer-hours"), "{dispatched}");
        // The one thing said about getting is that no money came: nothing is said to have arrived.
        assert_eq!(dispatched.matches("They got ").count(), 1, "{dispatched}");
    }

    #[test]
    fn routed_food_only_arrival_history_has_no_cash_or_new_dispatch_fulfillment() {
        let client = aid_arrival_client();
        let (_, arrival) = inspector(&client, OrganizerInspector::Receipts, 5);
        assert!(
            arrival.contains("Remote solidarity: we decided on it in period 2, it left in period 3, and this is how it stood in period 5."),
            "{arrival}"
        );
        assert!(
            !arrival.contains("left us") && !arrival.contains("0 parcels"),
            "{arrival}"
        );
        assert!(arrival.contains("We offered no money."), "{arrival}");
        assert!(arrival.contains("They got 3 parcels of food."), "{arrival}");
        assert!(
            arrival.contains("they said no, for 3 organizer-hours"),
            "{arrival}"
        );
        assert!(!arrival.contains("sending it took 8 hours"), "{arrival}");
        assert!(!arrival.contains("reserved $0.000018"), "{arrival}");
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
            text.contains("No food reached them, and none is on the road."),
            "{text}"
        );
        assert!(text.contains("They got $0.000012 in money."), "{text}");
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
        assert!(text.contains("They got 1 parcel of food"), "{text}");
        assert!(!text.contains("consumption credit"), "{text}");
        assert!(
            text.contains("Nothing we sent was enough to work together on"),
            "{text}"
        );
        assert!(!text.contains("no grant"));
    }

    #[test]
    fn aid_history_filters_current_snapshot_rows_without_reconstructing_older_postings() {
        let client = aid_history_client();
        let (_, before) = inspector(&client, OrganizerInspector::Receipts, 2);
        assert!(!before.contains("They got 4 parcels"), "{before}");
        assert!(!before.contains("left us, and sending it"), "{before}");

        // A later Ready snapshot carries only its actual current support row.
        // Historical inspection must not reconstruct its earlier dispatch costs.
        let client = aid_arrival_client();
        let (_, historical) = inspector(&client, OrganizerInspector::Receipts, 4);
        assert!(
            !historical.contains("how it stood in period 5"),
            "{historical}"
        );
        assert!(
            !historical.contains("left us, and sending it"),
            "{historical}"
        );
        assert!(!historical.contains("in money."), "{historical}");
        assert!(
            !historical.contains("In period 3, 4 parcels"),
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
            food: Some(
                babylon_persistence::runtime_session::OrganizerAidFoodPreview {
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
                },
            ),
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

    /// The plan to send `food` parcels and `cash_micros` under `terms`, ready to look over.
    fn aid_plan(
        terms: OrganizerMaterialAidPreview,
        food: u64,
        cash_micros: i128,
    ) -> OrganizerClient {
        let mut view = view();
        view.period = 0;
        view.aid_options = aid_options();
        OrganizerClient {
            view: Some(view),
            preview: Some(OrganizerPreview {
                review: None,
                allocation: OrganizerAllocation::Aid {
                    food_quantity: food,
                    cash_micros,
                },
                choice: if terms.kind == OrganizerAidKind::Local {
                    OrganizerChoice::LocalAid
                } else {
                    OrganizerChoice::RemoteAid
                },
                current_period: 0,
                resolves_period: 1,
                available_hours: 16,
                required_hours: 0,
                replaces_standing_work: false,
                refusal: None,
                observations: vec![],
            }),
            aid: vec![terms],
            ..OrganizerClient::default()
        }
    }

    fn aid_board(client: &OrganizerClient) -> String {
        super::super::aid_cards::shown(client)
            .expect("the gift's terms are known")
            .words()
    }

    #[test]
    fn a_gift_too_heavy_for_the_road_says_how_much_of_it_fits() {
        let text = aid_board(&aid_plan(aid_preview(), 5, 0));
        assert!(
            text.contains("The road has room for only 4,000 grams of it."),
            "{text}"
        );
    }

    #[test]
    fn aid_terms_distinguish_gift_sale_past_time_and_uncertain_shared_route() {
        let client = aid_plan(aid_preview(), 2, 10);
        let text = aid_board(&client);
        for told in [
            "Up to 2 parcels of food and $0.00001 go to Northern relief association.",
            "The people who give it have 12, need 4 and can spare 8.",
            "can give up to $0.00001 of it.",
            "Food like it sells for $0.000025 a parcel. A gift has no price.",
            "We don't know yet how many they have.",
            "It gets there in period 3 at the earliest, and it may be late.",
            "There's room for it on the road now, but businesses' freight can still take it.",
        ] {
            assert!(text.contains(told), "{told}: {text}");
        }
        let plan = review(&client, false, false, false);
        assert!(plan.contains(
            "Nothing is set aside yet: no money, no food, no room on the road and no hours"
        ));
    }

    #[test]
    fn a_gift_nobody_can_spare_says_that_nothing_would_go() {
        let mut terms = aid_preview();
        terms
            .food
            .as_mut()
            .expect("the fixture carries food terms")
            .donor_stock = 4;
        let none = aid_board(&aid_plan(terms.clone(), 1, 0));
        assert!(
            none.starts_with(
                "Nothing would go now: the people who give the food have none to spare."
            ),
            "{none}"
        );
        let cash = aid_board(&aid_plan(terms.clone(), 1, 10));
        assert!(
            cash.starts_with("Up to $0.00001 goes to Northern relief association, but no food"),
            "{cash}"
        );
        terms
            .food
            .as_mut()
            .expect("the fixture carries food terms")
            .donor_stock = 6;
        let some = aid_board(&aid_plan(terms, 3, 0));
        assert!(
            some.starts_with("Up to 2 of the 3 parcels of food go to Northern relief association."),
            "{some}"
        );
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
            text.contains("They've said they'd take money, but no food."),
            "{text}"
        );
        assert!(!text.contains("gift unavailable"), "{text}");
        assert!(
            text.contains("Working with us after it is their own choice"),
            "{text}"
        );
    }

    #[test]
    fn local_food_only_review_keeps_pantry_and_hours_independent_of_cash_funding() {
        let mut terms = aid_preview();
        terms.kind = OrganizerAidKind::Local;
        terms.recipient_actor_id = 94;
        terms.funding = OrganizerAidFunding::Unavailable;
        terms
            .food
            .as_mut()
            .expect("the fixture carries food terms")
            .transport = babylon_persistence::runtime_session::OrganizerAidTransportPreview::Local;
        let client = aid_plan(terms, 1, 0);

        assert!(
            client.choice_available(OrganizerChoice::LocalAid),
            "food receiving permits the food-only choice without cash funding"
        );
        let text = aid_board(&client);
        for told in [
            "Up to 1 parcel of food go to Harbor pantry collective.",
            "can spare 8",
            "Sending takes them 2 hours for each",
            "There's no money for it.",
            "It can reach them in period 1, if there's food to spare and there are hours for it.",
        ] {
            assert!(text.contains(told), "{told}: {text}");
        }
        assert!(!text.contains("own needs, cash and time"), "{text}");
        let review = review(&client, false, false, false);
        assert!(review.contains("Nothing is set aside yet"), "{review}");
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
            assert!(text.contains("It would leave in period 1."), "{text}");
            assert!(
                text.contains("They've said they'd take food and money"),
                "{text}"
            );
            assert!(
                text.contains("Working with us after it is their own choice"),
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
            assert!(
                text.contains("We don't know yet who this would go to"),
                "{text}"
            );
            assert!(!text.contains(label), "{text}");
            assert!(!text.contains("Harbor pantry collective"), "{text}");
        }
        view.period = 1;
        client.view = Some(view.clone());
        let stale = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(
            stale.contains("We don't know yet what we could send"),
            "{stale}"
        );
        assert!(stale.contains("Open this again in a moment"), "{stale}");
        assert!(!stale.contains("Current pantry"), "{stale}");
        assert!(!stale.contains("can spare 8"), "{stale}");
        assert!(!stale.contains(label), "{stale}");
        assert!(
            !stale.contains("They've said they'd take food and money"),
            "{stale}"
        );

        view.period = u64::MAX;
        client.view = Some(view.clone());
        client.aid[0].period = u64::MAX;
        let overflow = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(overflow.contains("The game ends before"), "{overflow}");
        assert!(
            !overflow.contains("It would leave in period 0"),
            "{overflow}"
        );

        view.aid_options[1].receiving_consent = OrganizerGiftConsent::Refuse;
        client.aid[0].receiving_consent = OrganizerGiftConsent::Refuse;
        let refused = client_approach(&client, &view, OrganizerChoice::RemoteAid);
        assert!(refused.contains(label), "{refused}");
        assert!(
            refused.contains("They've said they'd take money, but no food."),
            "{refused}"
        );
        assert!(
            refused.contains("Working with us after it is their own choice"),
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
                text.contains("We decided on it in period 0, and it leaves in period 1"),
                "{text}"
            );
            assert!(
                text.contains("\"What we've done\" shows what comes of it"),
                "{text}"
            );
            assert!(
                text.contains("We can't plan more remote solidarity until this is settled"),
                "{text}"
            );
            if period == 0 {
                assert!(text.contains("It hasn't left yet."), "{text}");
                assert!(!text.contains("It's on the road"), "{text}");
            } else {
                assert!(text.contains("It's on the road"), "{text}");
            }
            assert!(!text.contains("Refresh"), "{text}");
            assert!(!text.contains("consent is unverified"), "{text}");
            assert!(!text.contains("It would leave in period"), "{text}");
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
            text.contains("We don't know yet what we could send"),
            "{text}"
        );
        assert!(!text.contains("It's on the road"), "{text}");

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
        assert!(
            text.contains("We don't know yet who this would go to"),
            "{text}"
        );
        assert!(!text.contains("It's on the road"), "{text}");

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
            text.contains("They've said they'd take money, but no food."),
            "{text}"
        );
        assert!(!text.contains("It's on the road"), "{text}");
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
                    allocation: OrganizerAllocation::Aid {
                        food_quantity: 1,
                        cash_micros: 0,
                    },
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
                text.contains("THE PLAN IS SET · it plays out in period 6"),
                "{text}"
            );
            let board = aid_board(&client);
            for told in [
                "Once money arrives or the food is eaten, we ask them once",
                "Working with them takes 3 organizer-hours of ours, if we have them then.",
            ] {
                assert!(board.contains(told), "{told}: {board}");
            }
            assert!(!text.contains("organizer-hours committed"), "{text}");
            client.aid.clear();
            let missing = review(&client, false, false, false);
            assert!(
                missing.contains("We don't know yet what we could send"),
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
            report.contains("Fixture collective in period 260: 16 organizer-hours"),
            "{report}"
        );
        assert!(
            report.contains("31 plans finished and 12 reports"),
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
            reports_maintenance: false,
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
            strike_spread: Vec::new(),
            strike_help: None,
            members_hours: None,
            strike_forecast: Vec::new(),
            county_workplaces: Vec::new(),
            county_landlords: Vec::new(),
            faction: None,
            county_lender: None,
            county_doors: None,
            landlords: Vec::new(),
            street: None,
            lender: None,
            without_homes: None,
            investigated_workplaces: Vec::new(),
            organizing_demands: Vec::new(),
            county_forecast: Vec::new(),
            cadre_jobs: Vec::new(),
            won_contracts: Vec::new(),
            common_land: None,
            care: None,
            pay_cuts: None,
            prison_work: None,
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
        assert!(text.contains("Seen in period 2, an old report"), "{text}");
        assert!(text.contains("Fixture workplace contacts"), "{text}");
        assert!(
            text.contains("we heard in period 3. We asked for it"),
            "{text}"
        );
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
            first.contains("Fixture workplace contacts: they took part."),
            "{first}"
        );
        assert!(first.contains("We got no report"), "{first}");
        assert!(!first.contains("withheld"), "{first}");
        assert!(!first.contains("Contact recorded"), "{first}");
        let second = aftermath(&OrganizerClient::default(), &view, 2);
        assert!(
            second.starts_with("Our routine ran: 8 organizer-hours."),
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
        assert!(expired.contains("WHO WE HAVE AN AGREEMENT WITH · period 5"));
        assert!(expired.contains("You're looking at period 2."));
        assert!(expired.contains("Not in force now"));
        assert!(!expired.contains("In force now"));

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
        assert!(renewed.contains("In force now"));
        assert!(renewed.contains("periods 4–6"));
        assert!(renewed.contains("as they stand now"));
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
        assert!(automatic.contains("It came without our asking"));
        assert!(automatic.contains("It comes from Fixture workplace contacts"));
        assert!(!automatic.contains("source actor 92"));
        assert!(!automatic.contains("before our first period"));
        item.observed_period = 0;
        item.acquired_period = 0;
        assert!(observation(&view, &item, 5).contains("It's from before our first period"));
        item.receipt_id = Some([7; 32]);
        assert!(observation(&view, &item, 5).contains("It reached us because we asked"));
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
        .contains("They couldn't get all they need themselves"));
        assert!(!aftermath(
            &client,
            client
                .view
                .as_ref()
                .expect("the fixture set the optional field before this read"),
            2
        )
        .contains("got $0.00"));
        let text = collection_history(&client, &view, 3);
        assert!(text.contains("We decided to ask in period 2, and this came of it in period 3"));
        assert!(text.contains("got $0.00, for 0 shared hours"));
        assert!(text.contains("They couldn't get all they need themselves"));
        assert!(text.contains("doesn't make them members"));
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
        assert!(card.contains("for up to $0.40. It takes 2 shared hours"));
        assert!(card.contains("as they stand in period 3"));
        assert!(card.contains("the game's own design"));
        assert!(card.contains("see to their own needs"));
        assert!(card.contains("Nothing is set aside until then"));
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
        assert!(actual.contains("got $0.000004, for 2 shared hours"));
        assert!(actual.contains("They gave part of it."));
        assert!(
            collection_history(&partially_collected, &partial_view, resolved_period)
                .contains("They gave part of it.")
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
            "1,234,567 hours",
            "9,876,543 kg",
            "1,000,000 hours",
            "9,000,000 kg",
        ] {
            assert!(
                text.contains(quantity),
                "report retains exact grouped quantity {quantity}: {text}"
            );
        }
    }
}
