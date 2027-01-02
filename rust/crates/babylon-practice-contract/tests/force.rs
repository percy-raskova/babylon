//! The shared force shape (ADR347 B.1).
use babylon_kernel::economic_identity::QcewOwnership;
use babylon_practice_contract::{
    CityPdConfig, DetentionTerms, EventCost, ForceDetention, ForceError, ForceJurisdiction,
    ForceKind, ForcePayroll, StateForces, CITY_PD_SCHEMA_VERSION, DETENTION_LENGTH_DOMAIN,
};

const WAGE: i128 = 24_000_000;

fn state_police() -> ForcePayroll {
    ForcePayroll {
        kind: ForceKind::StatePolice,
        actor_id: 26,
        jurisdiction: ForceJurisdiction::State(*b"26"),
        positions: 3856,
        hours_per_position: 160,
        hourly_wage_micros: WAGE,
        payroll_micros: 3856 * 160 * WAGE,
        payroll_site_account_id: [2; 32],
        detention: Some(
            ForceDetention::priced(ForceKind::StatePolice, 8, WAGE, Some((1, 20_000_000)))
                .expect("the state terms price"),
        ),
    }
}

fn federal() -> ForcePayroll {
    ForcePayroll {
        kind: ForceKind::Federal,
        actor_id: 1,
        jurisdiction: ForceJurisdiction::Nation,
        positions: 1100,
        hours_per_position: 160,
        hourly_wage_micros: WAGE,
        payroll_micros: 1100 * 160 * WAGE,
        payroll_site_account_id: [1; 32],
        detention: Some(
            ForceDetention::priced(ForceKind::Federal, 8, WAGE, None)
                .expect("the federal terms price"),
        ),
    }
}

#[test]
fn each_kind_names_its_owner_its_longest_detention_and_its_own_draw_domain() {
    assert_eq!(ForceKind::CityPd.owner(), QcewOwnership::LocalGovernment);
    assert_eq!(
        ForceKind::StatePolice.owner(),
        QcewOwnership::StateGovernment
    );
    assert_eq!(ForceKind::Federal.owner(), QcewOwnership::FederalGovernment);
    assert_eq!(ForceKind::CityPd.longest_detention_periods(), 3);
    assert_eq!(ForceKind::StatePolice.longest_detention_periods(), 3);
    assert_eq!(ForceKind::Federal.longest_detention_periods(), 12);
    assert_eq!(ForceKind::CityPd.length_domain(), DETENTION_LENGTH_DOMAIN);
    assert_eq!(
        ForceKind::StatePolice.length_domain(),
        "state-force/detention-length"
    );
    assert_eq!(
        ForceKind::Federal.length_domain(),
        "federal-force/detention-length"
    );
    assert!(ForceKind::StatePolice.allows_support());
    assert!(!ForceKind::Federal.allows_support());
}

#[test]
fn a_force_is_paid_its_positions_hours_at_its_wage() {
    for force in [state_police(), federal()] {
        assert_eq!(force.validate(), Ok(()));
        assert_eq!(
            force.paid_time(),
            Ok(EventCost {
                hours: force.positions * 160,
                money_micros: force.payroll_micros,
            })
        );
        let detention = force.detention.expect("terms");
        assert_eq!(
            detention.price,
            EventCost {
                hours: 8,
                money_micros: 192_000_000
            },
            "eight force hours at the force's wage"
        );
    }
    assert_eq!(
        state_police()
            .detention
            .and_then(|d| d.support_hourly_micros),
        Some(20_000_000),
        "state support is one period at the local wage"
    );
    assert_eq!(
        federal().detention.and_then(|d| d.support_hourly_micros),
        None
    );
}

#[test]
fn a_malformed_force_is_refused() {
    let mut zero_actor = state_police();
    zero_actor.actor_id = 0;
    assert_eq!(zero_actor.validate(), Err(ForceError::InvalidId));
    let mut no_positions = state_police();
    no_positions.positions = 0;
    assert_eq!(no_positions.validate(), Err(ForceError::Empty));
    let mut wrong_payroll = federal();
    wrong_payroll.payroll_micros -= 1;
    assert_eq!(wrong_payroll.validate(), Err(ForceError::Payroll));
    assert_eq!(
        ForceDetention::priced(ForceKind::Federal, 8, WAGE, Some((1, WAGE))),
        Err(ForceError::Detention),
        "the federal force allows no support"
    );
    assert_eq!(
        ForceDetention::priced(ForceKind::StatePolice, 8, WAGE, None),
        Err(ForceError::Detention),
        "the state force allows support"
    );
    assert_eq!(
        ForceDetention::priced(ForceKind::StatePolice, 0, WAGE, Some((1, WAGE))),
        Err(ForceError::Detention),
        "a detention takes some of the force's time"
    );
    assert_eq!(
        babylon_practice_contract::force_payroll_micros(u64::MAX, u64::MAX, i128::MAX),
        Err(ForceError::Arithmetic)
    );
    let swapped = StateForces {
        state_police: Some(federal()),
        federal: None,
    };
    assert_eq!(swapped.validate(), Err(ForceError::InvalidId));
}

#[test]
fn city_pd_gives_its_shared_part_unchanged() {
    let config = CityPdConfig {
        schema_version: CITY_PD_SCHEMA_VERSION,
        campaign_id: [1; 16],
        actor_id: 7,
        authority_id: [2; 16],
        county: *b"26163",
        public_account_id: [3; 32],
        agency_account_id: [4; 32],
        investigator_household_account_id: [5; 32],
        investigator_entitlement_id: [6; 32],
        labor_unit_id: [7; 32],
        visit_hours: 1,
        hourly_wage_micros: WAGE,
        visit_cost_micros: WAGE,
        appropriation_micros: WAGE,
        appropriation_priority: 0,
        payroll_site_account_id: [18; 32],
        payroll_positions: 3529,
        payroll_hours_per_position: 160,
        payroll_site_hours: None,
        payroll_micros: 3529 * 160 * WAGE,
        visits_per_period: 1,
        content_digest: [8; 32],
        policy_source_digest: [9; 32],
    };
    let bytes = babylon_practice_contract::encode_city_pd_config(&config).expect("encodes");
    let terms = DetentionTerms {
        price: EventCost {
            hours: 8,
            money_micros: 8 * WAGE,
        },
        support_hourly_micros: 20_000_000,
    };
    let payroll = config.payroll(Some(&terms));
    assert_eq!(payroll.validate(), Ok(()));
    assert_eq!(payroll.kind, ForceKind::CityPd);
    assert_eq!(payroll.jurisdiction, ForceJurisdiction::Place(*b"26163"));
    assert_eq!(payroll.payroll_micros, config.payroll_micros);
    assert_eq!(
        payroll.paid_time(),
        Ok(EventCost {
            hours: 3529 * 160,
            money_micros: config.payroll_micros
        })
    );
    assert_eq!(
        babylon_practice_contract::encode_city_pd_config(&config).expect("encodes"),
        bytes,
        "the config's bytes do not change"
    );
    let budgets = StateForces {
        state_police: Some(state_police()),
        federal: None,
    }
    .paid_time(&payroll)
    .expect("budgets");
    assert_eq!(
        budgets.keys().copied().collect::<Vec<_>>(),
        vec![ForceKind::CityPd, ForceKind::StatePolice],
        "a force the campaign does not carry has no budget"
    );
}
