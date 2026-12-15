//! What a call of a stoppage asks in money (ADR323 PF3, PF10): the rate of an hour at the organization's workplace
//! and its own households' hours there, read from the world as a period opens. The practice contract holds no
//! money, so the organizer's notice carries the two only where this module discloses them.

use babylon_material_circuit::{
    CircuitAccounting, LaborCompensation, MaterialCircuitState, SiteId, UnitId,
};
use babylon_practice_contract::{OrganizerConfig, OrganizerState, OrganizerStrikePay};
use babylon_tick::material_world;

/// The pay of the organization's own households at its workplace in the period that opens: the rate their people
/// are paid an hour there and those people's hours on the rolls. Its own households are its members whole on its
/// roster (ADR348 R6); a member slice's hours are a part of its group's, which the meeting's notice counts by
/// households. None where the campaign offers no call, the world holds no money, none of its households is paid
/// a wage there, or they have no hours there.
pub(super) fn disclosed(
    config: &OrganizerConfig,
    organizer: &OrganizerState,
    state: &MaterialCircuitState,
) -> Option<OrganizerStrikePay> {
    let terms = config.strike?;
    let key = (
        SiteId::from_bytes(terms.site_id),
        UnitId::from_bytes(terms.unit_id),
    );
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return None;
    };
    let members = material_world::member_households(config, organizer);
    let mut rate = None;
    let mut member_hours: u64 = 0;
    for employment in &economy.employment {
        let LaborCompensation::Wage(wage) = employment.compensation else {
            continue;
        };
        if (employment.site_id, employment.unit_id) != key || !members.contains(&employment.payee) {
            continue;
        }
        let hours = economy
            .member_labor
            .iter()
            .filter(|row| row.member_id == employment.member_id && row.period == state.period)
            .try_fold(0_u64, |sum, row| sum.checked_add(row.available_hours))?;
        if hours == 0 {
            continue;
        }
        rate.get_or_insert(wage);
        member_hours = member_hours.checked_add(hours)?;
    }
    Some(OrganizerStrikePay {
        rate_micros_per_hour: u64::try_from(rate?.micro_units()).ok()?,
        member_hours,
    })
}

#[cfg(test)]
mod tests {
    use super::disclosed;
    use crate::organizer_aid_fixture as fixture;
    use babylon_practice_contract::{OrganizerStrikePay, OrganizerStrikeTerms};

    #[test]
    fn the_notice_discloses_the_rate_and_the_hours_of_the_organizations_own_households() {
        let session = fixture::authored_session(
            crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
            fixture::config(),
            false,
            false,
        );
        let state = session.material().state();
        let mut config = fixture::config();
        // The fixture keeps no book, so its own households are the ones it binds.
        let organizer = babylon_practice_contract::initial_organizer_state(&config)
            .expect("the campaign opens");
        assert_eq!(
            disclosed(&config, &organizer, state),
            None,
            "a campaign that offers no call discloses no pay"
        );
        config.strike = Some(OrganizerStrikeTerms {
            site_id: fixture::site(1).as_bytes(),
            unit_id: fixture::hours().as_bytes(),
        });
        assert_eq!(
            disclosed(&config, &organizer, state),
            Some(OrganizerStrikePay {
                rate_micros_per_hour: 1,
                member_hours: 4,
            }),
            "the fixture's household works four hours at the first workplace for one micro-unit an hour"
        );
        config.strike = Some(OrganizerStrikeTerms {
            site_id: fixture::site(2).as_bytes(),
            unit_id: fixture::hours().as_bytes(),
        });
        assert_eq!(
            disclosed(&config, &organizer, state).map(|pay| pay.member_hours),
            Some(8),
            "the hours are the hours at the workplace of the call"
        );
        config
            .participants
            .retain(|participant| participant.contributor_id != 201);
        assert_eq!(
            disclosed(&config, &organizer, state),
            None,
            "an organization with no household of its own has no pay to disclose"
        );
    }
}
