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
use babylon_material_circuit::MaterialCircuitState;
use babylon_practice_contract::{
    EngagementCard, EngagementCityPd, EngagementFaction, EngagementStateSide, OrganizationMemberId,
    OrganizerConfig, OrganizerState, PublicVenueHistory, StateForces, ENGAGEMENT_PAID_WHOLE_BPS,
};

use super::doctrine_purchase;
use super::{CityPdRegister, MaterialWorldError};

/// The county `config`'s organization fights its engagements in, as its five-digit FIPS code: its
/// home county ([`doctrine_purchase::home_county`]), the county of the organizer's own household.
///
/// A Contact site is one of the agitation terms' two cells, the hexes of the organization's own
/// workplace and neighbourhood, or an immediate neighbour of one (`is_legal_site`), and the
/// runtime holds no hex-to-county index, so every site's county is the organization's own. A
/// fight's household decks deal only the pools of this county (ADR368 and ADR369 as amended
/// 2026-12-18). None where the organization has no home county: its fights deal no household
/// card.
#[must_use]
pub(crate) fn engagement_county(
    state: &MaterialCircuitState,
    config: &OrganizerConfig,
) -> Option<[u8; 5]> {
    doctrine_purchase::home_county(state, config).map(|county| county.geoid().as_bytes())
}

/// City PD's usable share at the last close, in basis points. Its patrols come to that share of its
/// fights (ADR504 R2). The whole where the campaign plays no City PD, or its county keeps no book of debts or
/// has not paid the force's row yet.
#[must_use]
pub(crate) fn paid_bps(city_pd: Option<&CityPdRegister>, circuit: &MaterialCircuitState) -> u16 {
    city_pd
        .and_then(|pd| pd.paid_share(circuit))
        .filter(|(paid, asked)| *asked > 0 && (0..=*asked).contains(paid))
        .and_then(|(paid, asked)| {
            // Rounded up, so a share that pays a whole officer never loses them to the rounding.
            paid.checked_mul(i128::from(ENGAGEMENT_PAID_WHOLE_BPS))
                .and_then(|share| share.checked_add(asked - 1))
                .map(|share| share / asked)
        })
        .and_then(|share| u16::try_from(share).ok())
        .unwrap_or(ENGAGEMENT_PAID_WHOLE_BPS)
}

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
    /// The county's faction, where the organization can go to it instead of to the State (ADR507).
    pub sought: Option<EngagementFaction>,
    /// The dice key of the period's engagement.
    pub key: [u8; 32],
}

/// The engagement `config`'s organization would be dealt at `site` in `period`, from its
/// `opening` book with the members of `held` held, City PD's opening register, the `venue` whose records say which
/// acts on its file were fights and called strikes, the share of its payroll the county had
/// paid as that register closed (`paid_bps`) and `forces`; its
/// household cards are those of the site's county, read from `circuit` ([`engagement_county`]).
///
/// # Errors
///
/// `Organizer` when the replay identity cannot key the engagement's dice.
#[allow(
    clippy::too_many_arguments,
    reason = "the offer reads each opening register section by name"
)]
pub(crate) fn offer(
    circuit: &MaterialCircuitState,
    city_pd: Option<&CityPdRegister>,
    venue: Option<&PublicVenueHistory>,
    paid_bps: u16,
    forces: &StateForces,
    rng: RngSeedContext<'_>,
    period: u64,
    config: &OrganizerConfig,
    opening: &OrganizerState,
    held: &BTreeSet<OrganizationMemberId>,
    site: u64,
) -> Result<EngagementOffer, MaterialWorldError> {
    let county = engagement_county(circuit, config);
    let deck =
        babylon_practice_contract::organizer_movement_deck(config, opening, site, county, held);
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
    let answered: BTreeSet<[u8; 32]> = venue
        .iter()
        .flat_map(|history| &history.records)
        .filter(|record| record.kind.brings_officers())
        .map(|record| record.source_id)
        .collect();
    let mut state = babylon_practice_contract::engagement_state_side(
        city_pd.map(|pd| EngagementCityPd {
            config: &pd.config,
            cases: &pd.state.cases,
            answered: &answered,
        }),
        paid_bps,
        opening,
        forces,
        period,
        informant,
        county,
    );
    // Whoever weighs the fight is told what a win would do to the militia, whichever side goes to the other (ADR507).
    let mut sought = babylon_practice_contract::sought_side(opening, period);
    let chance = babylon_practice_contract::faction_chance(config, opening, period);
    for side in state.faction.iter_mut().chain(&mut sought) {
        side.chance = chance;
    }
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
        sought,
        key,
    })
}
