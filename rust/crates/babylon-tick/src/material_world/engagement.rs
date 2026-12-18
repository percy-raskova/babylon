//! Contact's engagement in the material period (the Director's ruling of 2026-12-17): what an
//! engagement at a site is dealt, read the same way for the runtime's offer and for the tick that
//! fights it.
//!
//! The movement's deck is the organization's opening book, less the members held in the period;
//! the State's is City PD's opening file and visits, the forces whose reserve has recovered, and the
//! ultra-left check. The dice are the campaign seed's engagement stream at the period. A deck that
//! changed between the offer and the tick refuses the engagement (the command carries the deck's
//! digest), so an offer read from a stale register costs the player the fight, never the sim's
//! determinism.

use std::collections::BTreeSet;

use babylon_kernel::replay::RngSeedContext;
use babylon_practice_contract::{
    EngagementCard, EngagementStateSide, OrganizationMemberId, OrganizerConfig, OrganizerState,
    StateForces,
};

use super::{CityPdRegister, MaterialWorldError};

/// What an engagement at one site is dealt in one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngagementOffer {
    /// The period the engagement would be fought in.
    pub period: u64,
    /// The agitation site the engagement would be fought at.
    pub site: u64,
    /// The movement's deck, in card-identity order; a command names its hand by position here.
    pub deck: Vec<EngagementCard>,
    /// The digest a command carries so the tick can tell the deck has not changed.
    pub deck_digest: [u8; 32],
    /// The State's side of the county, from which the State's deck is dealt.
    pub state: EngagementStateSide,
    /// The dice key of the period's engagement.
    pub key: [u8; 32],
}

/// The engagement `config`'s organization would be dealt at `site` in `period`, from its
/// `opening` book with the members of `held` held, City PD's opening register and `forces`.
///
/// # Errors
///
/// `Organizer` when the replay identity cannot key the engagement's dice.
#[allow(
    clippy::too_many_arguments,
    reason = "the offer reads each opening register section by name"
)]
pub(crate) fn offer(
    city_pd: Option<&CityPdRegister>,
    forces: &StateForces,
    rng: RngSeedContext<'_>,
    period: u64,
    config: &OrganizerConfig,
    opening: &OrganizerState,
    held: &BTreeSet<OrganizationMemberId>,
    site: u64,
) -> Result<EngagementOffer, MaterialWorldError> {
    let deck = babylon_practice_contract::organizer_movement_deck(config, opening, site, held);
    // City PD runs informants only once the State's tree holds the node (ADR369 R1).
    let informant = city_pd
        .and_then(|pd| pd.state_tree.as_ref())
        .is_some_and(|record| {
            babylon_practice_contract::tags(
                &babylon_practice_contract::state_tree_catalog(),
                &record.holding,
            )
            .iter()
            .any(|tag| tag.as_str() == babylon_practice_contract::INFORMANT_TAG)
        });
    let state = babylon_practice_contract::engagement_state_side(
        city_pd.map(|pd| (&pd.config, pd.state.cases.as_slice())),
        opening,
        forces,
        period,
        informant,
    );
    let key = babylon_practice_contract::engagement_key(
        rng.session,
        rng.seed,
        period,
        config.controlled_actor_id,
    )?;
    Ok(EngagementOffer {
        period,
        site,
        deck_digest: babylon_practice_contract::engagement_deck_digest(&deck),
        deck,
        state,
        key,
    })
}
