//! To whom or what each act is done (ADR420 K2, K4).

use super::{EventActor, EventTarget};
use crate::{
    OrganizerChoice, OrganizerConfig, OrganizerInquiry, OrganizerReceipt, OrganizerStrikeTerms,
};

/// Whom the organizer's acts can be done to: what the campaign fixes, and the call a withdrawal
/// takes back.
#[derive(Debug, Clone, Copy)]
pub struct OrganizerActParties<'a> {
    pub config: &'a OrganizerConfig,
    /// The workplace of the call that stood when the period opened, or none.
    pub standing_call: Option<OrganizerStrikeTerms>,
    /// City PD's actor identity, in a campaign that keeps it.
    pub city_pd: Option<u64>,
    /// The county administration's actor identity, in a campaign that keeps it.
    pub county_administration: Option<u64>,
}

impl<'a> OrganizerActParties<'a> {
    /// The parties of a campaign with no agency and no call standing.
    #[must_use]
    pub const fn of(config: &'a OrganizerConfig) -> Self {
        Self {
            config,
            standing_call: None,
            city_pd: None,
            county_administration: None,
        }
    }

    /// To whom or what the act `receipt` records is done.
    ///
    /// An act whose other side the campaign does not keep is an act on the organization itself:
    /// the order still stands on its record, and nobody else is named who is not there.
    #[must_use]
    pub fn target(&self, receipt: &OrganizerReceipt) -> EventTarget {
        let itself = EventTarget::Actor(EventActor::Organization(receipt.actor_id));
        let agency = |id: Option<u64>| {
            id.map_or(itself, |id| {
                EventTarget::Actor(EventActor::StateApparatus(id))
            })
        };
        match receipt.choice {
            OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace))
            | OrganizerChoice::OrganizeAt { workplace } => workplace.into(),
            OrganizerChoice::Inquiry(
                OrganizerInquiry::WorkLost | OrganizerInquiry::MaintenanceReceived,
            ) => own_workplace_target(self.config),
            OrganizerChoice::SendToPrison { work: Some(work) } => {
                crate::prison_workplace(work.prison).into()
            }
            OrganizerChoice::CallStrike { workplace, .. } => {
                crate::workplace_of(self.config, workplace).map_or(itself, EventTarget::from)
            }
            OrganizerChoice::WithdrawStrike => self
                .standing_call
                .or(self.config.strike)
                .map_or(itself, EventTarget::from),
            OrganizerChoice::LocalAid
            | OrganizerChoice::RemoteAid
            | OrganizerChoice::Reinforce
            | OrganizerChoice::Hold
            | OrganizerChoice::ResumeStanding => {
                crate::organizer::partner_for_choice(self.config, receipt.choice)
                    .map_or(itself, |partner| {
                        EventTarget::Actor(EventActor::Organization(partner.actor_id))
                    })
            }
            OrganizerChoice::InviteToHearing(_) => {
                self.config.hearing.as_ref().map_or(itself, |hearing| {
                    EventTarget::Actor(EventActor::Organization(hearing.claimant_actor_id))
                })
            }
            OrganizerChoice::Agitate { .. }
            | OrganizerChoice::Canvass { .. }
            | OrganizerChoice::ReviewContact(_)
            | OrganizerChoice::MeetTenants { .. }
            | OrganizerChoice::MeetOwners { .. }
            | OrganizerChoice::StandAtDoors { .. }
            | OrganizerChoice::TakeIn => EventTarget::Households,
            OrganizerChoice::CallRentStrike { landlord }
            | OrganizerChoice::EndRentStrike { landlord } => {
                EventTarget::Actor(EventActor::Organization(landlord))
            }
            // The county's faction holds no actor's place yet (ADR481), so going to it names nobody else.
            OrganizerChoice::Engage(engagement) if engagement.seeks_faction => itself,
            OrganizerChoice::Engage(_) => agency(self.city_pd),
            OrganizerChoice::FileCandidacy { .. } | OrganizerChoice::MoveBill { .. } => {
                agency(self.county_administration)
            }
            OrganizerChoice::Collect
            | OrganizerChoice::PauseStanding
            | OrganizerChoice::DeclareDoctrine { .. }
            | OrganizerChoice::DeclareCampaign { .. }
            | OrganizerChoice::SendMembers { .. }
            | OrganizerChoice::SendToPrison { work: None } => itself,
        }
    }
}

/// The organization's own workplace as a target: the site its campaign may call a stoppage at.
///
/// A campaign without the pay fight records no site for the workplace, so there the act names the
/// organization whose workplace it is.
#[must_use]
pub fn own_workplace_target(config: &OrganizerConfig) -> EventTarget {
    config.strike.map_or(
        EventTarget::Actor(EventActor::Organization(config.controlled_actor_id)),
        EventTarget::from,
    )
}

impl From<OrganizerStrikeTerms> for EventTarget {
    fn from(workplace: OrganizerStrikeTerms) -> Self {
        Self::Workplace {
            site_id: workplace.site_id,
            unit_id: workplace.unit_id,
        }
    }
}
