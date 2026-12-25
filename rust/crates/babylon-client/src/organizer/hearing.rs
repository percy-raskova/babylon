//! Player-facing hearing notice, committed minutes, and county review.
use super::ui::{self, DetailControls, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    OrganizerAidKind, OrganizerChoice, OrganizerHearingDelegation, OrganizerHearingMandate,
    OrganizerHearingNotice, OrganizerHearingOffer, OrganizerHearingOutcome,
    OrganizerHearingReceipt, OrganizerHearingResponse, OrganizerHearingReview,
    OrganizerHearingSeat, OrganizerKnownAidPartner, OrganizerView,
};
use bevy::prelude::*;
use std::fmt::Write as _;

pub(super) fn invitee(view: &OrganizerView) -> Option<&OrganizerKnownAidPartner> {
    view.aid_partners
        .iter()
        .find(|partner| partner.kind == OrganizerAidKind::Local)
}

pub(super) fn invitation(view: &OrganizerView) -> Option<&OrganizerHearingNotice> {
    view.hearing
        .as_ref()
        .filter(|hearing| Some(hearing.period) == view.period.checked_add(1))
        .filter(|_| invitee(view).is_some())
}

fn minutes(view: &OrganizerView, period: u64) -> Option<&OrganizerHearingReceipt> {
    view.hearing_receipt
        .as_ref()
        .filter(|receipt| receipt.period <= period)
}

pub(super) fn committed_review(
    view: &OrganizerView,
    period: u64,
) -> Option<&OrganizerHearingReview> {
    let hearing = minutes(view, period)?;
    view.hearing_review.as_ref().filter(|review| {
        review.period <= period
            && review.period == hearing.review_period
            && review.hearing_receipt_id == hearing.receipt_id
            && review.county_geoid == hearing.county_geoid
    })
}

pub(super) fn map_entry<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<(&'a str, u64, &'static str)> {
    if client.campaign != Some(*session.campaign.as_uuid()) {
        return None;
    }
    let view = client.view.as_ref()?;
    let period = session.viewed_tick;
    if let Some(review) = committed_review(view, period) {
        return Some((&review.county_geoid, review.period, "County review"));
    }
    if let Some(receipt) = minutes(view, period) {
        return Some((&receipt.county_geoid, receipt.period, "Hearing minutes"));
    }
    if view.period != period || session.durable_tick != period {
        return None;
    }
    let hearing = view.hearing.as_ref()?;
    invitee(view)?;
    Some((&hearing.county_geoid, hearing.period, "Hearing notice"))
}

pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    map_entry(client, session).is_some()
}

pub(super) const fn label(offer: OrganizerHearingOffer) -> &'static str {
    match offer {
        OrganizerHearingOffer::ClaimantOnly => "Invite, but the claimants speak last",
        OrganizerHearingOffer::JointMinutes => "Invite on equal terms",
    }
}

pub(super) const fn terms(offer: OrganizerHearingOffer) -> &'static str {
    match offer {
        OrganizerHearingOffer::ClaimantOnly => {
            "The claimants speak first and last. Only their delegate has to come and agree."
        }
        OrganizerHearingOffer::JointMinutes => {
            "The claimants speak first and the group we invite replies. Both delegates have to come and agree."
        }
    }
}

pub(super) fn spawn_choices(body: &mut ChildSpawnerCommands) {
    body.spawn((ui::column(), DetailControls(OrganizerInspector::Hearing)))
        .with_children(|panel| {
            for offer in [
                OrganizerHearingOffer::JointMinutes,
                OrganizerHearingOffer::ClaimantOnly,
            ] {
                ui::button(
                    panel,
                    super::presentation::choice(OrganizerChoice::InviteToHearing(offer)),
                    OrganizerAction::Choose(OrganizerChoice::InviteToHearing(offer)),
                );
            }
        });
}

pub(super) fn notice(view: &OrganizerView, period: u64, live: bool) -> String {
    if let Some(receipt) = minutes(view, period) {
        return report(receipt, committed_review(view, period));
    }
    if let (Some(hearing), Some(partner)) = (&view.hearing, invitee(view)) {
        if live && view.period == period {
            let decision = if invitation(view).is_some() {
                format!(
                    "\n\nOn equal terms · {}\n\nClaimants speak last · {}\n\nEither way, a delegate who comes can put a demand on record. Their members decide how far a delegate may go, and anything past that goes back to them. If we invite nobody, the claimants still speak, and nobody is promised a turn at the next review.",
                    terms(OrganizerHearingOffer::JointMinutes),
                    terms(OrganizerHearingOffer::ClaimantOnly),
                )
            } else {
                "\n\nInvitations open in the period before the hearing.".into()
            };
            return format!(
                "The county holds a hearing in period {}. This is how it looks in period {}.\n\nWho has a seat · {}\n{}\n{}\n\nWho we can invite · {}\n{}\n{}\n\nInviting them takes {} of our hours, and each group that comes gives {} hours of its own. The county looks at it again in period {}. A hearing hands out no help itself.{decision}",
                hearing.period,
                view.period,
                hearing.claimant_label,
                delegation(&hearing.claimant_delegation),
                hearing.claimant_claim,
                partner.label,
                delegation(&hearing.partner_delegation),
                hearing.partner_claim,
                hearing.attendance_hours,
                hearing.attendance_hours,
                hearing.review_period,
            );
        }
    }
    "There was no hearing in this period.".into()
}

fn report(receipt: &OrganizerHearingReceipt, review: Option<&OrganizerHearingReview>) -> String {
    let outcome = match receipt.outcome {
        OrganizerHearingOutcome::NoOffer => {
            "We invited nobody. The claimants still had their seat."
        }
        OrganizerHearingOutcome::NoQuorum => {
            "A delegate who had to be there didn't come, so nothing was agreed."
        }
        OrganizerHearingOutcome::ReferredToMembers => {
            "It went back to the members, because it was more than a delegate could agree to."
        }
        OrganizerHearingOutcome::Settled if receipt.offer == Some(OrganizerHearingOffer::ClaimantOnly) => {
            "The claimants’ delegate agreed for the households behind them. It covers the claimants alone."
        }
        OrganizerHearingOutcome::Settled => {
            "Both delegates agreed, for the households behind them."
        }
    };
    let mut text = format!("The Wayne hearing, period {}\n\n{outcome}", receipt.period);
    if let Some(offer) = receipt.offer {
        let _ = write!(text, "\nOn what terms · {}", terms(offer));
    }
    for testimony in &receipt.testimony {
        let _ = write!(
            text,
            "\n\nPut on record in period {} by {}\n{}",
            testimony.period, testimony.delegate_label, testimony.claim
        );
    }
    append_seat(&mut text, "Who had a seat", &receipt.claimant);
    append_seat(&mut text, "Who we could invite", &receipt.partner);
    if review.is_none() && receipt.outcome == OrganizerHearingOutcome::Settled {
        let _ = write!(
            text,
            "\n\nWho speaks at the review in period {}",
            receipt.review_period
        );
        append_turns(&mut text, receipt, &receipt.review_access_actor_ids);
    }
    text.push_str("\nA hearing hands out no help itself.");
    if let Some(review) = review {
        let mut report_back = format!("The county's review, period {}", review.period);
        if review.speaker_actor_ids.is_empty() {
            report_back.push_str("\nNobody had been promised a turn to speak.");
        } else {
            report_back.push_str("\nThese people spoke.");
            append_turns(&mut report_back, receipt, &review.speaker_actor_ids);
        }
        report_back.push_str("\n\n");
        report_back.push_str(&text);
        return report_back;
    }
    text
}

fn append_turns(text: &mut String, hearing: &OrganizerHearingReceipt, speakers: &[u64]) {
    for (turn, actor) in ["First", "Then"].into_iter().zip(speakers) {
        if let Some(seat) = [&hearing.claimant, &hearing.partner]
            .into_iter()
            .find(|seat| seat.actor_id == *actor)
        {
            let _ = write!(text, "\n{turn} · {}", seat.label);
        }
    }
}

fn delegation(value: &OrganizerHearingDelegation) -> String {
    let unit = if value.authorizing_households == 1 {
        "household"
    } else {
        "households"
    };
    format!(
        "{}, speaking for {} {unit}",
        value.delegate_label, value.authorizing_households
    )
}

fn append_seat(text: &mut String, role: &str, seat: &OrganizerHearingSeat) {
    let detail = match seat.response {
        OrganizerHearingResponse::NotInvited => "We didn't invite them.",
        OrganizerHearingResponse::Withheld => "Their members didn't want a delegate to go.",
        OrganizerHearingResponse::NoTime => "They didn't have the hours to come.",
        OrganizerHearingResponse::Attended => match seat.mandate {
            Some(OrganizerHearingMandate::Withhold) | None => "They came.",
            Some(OrganizerHearingMandate::EitherProceduralOffer) => {
                "Their delegate could agree to either proposal as it stood."
            }
            Some(OrganizerHearingMandate::SpeakOnly) => {
                "Their delegate could speak, but had to take any agreement back to the members."
            }
            Some(OrganizerHearingMandate::Settle(OrganizerHearingOffer::ClaimantOnly)) => {
                "Their delegate could agree only if the claimants speak last."
            }
            Some(OrganizerHearingMandate::Settle(OrganizerHearingOffer::JointMinutes)) => {
                "Their delegate could agree on equal terms, with a turn at the next review."
            }
        },
    };
    let _ = write!(text, "\n\n{role} · {}\n{detail}", seat.label);
    if seat.response == OrganizerHearingResponse::Attended {
        let _ = write!(text, "\n{}", delegation(&seat.delegation));
    }
}
