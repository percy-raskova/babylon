//! Organizing at a workplace of the county (ADR360): the organizer names a workplace of the
//! organization's county that the campaign captured; a contact made there lets the readiness of
//! the campaign's workplace hex reach the household groups paid a wage there, invited as slices by
//! the exact split ADR348 uses at the organization's own workplace; a slice that joins makes the
//! workplace a place the organization may call (ADR349). A question about a county workplace is
//! asked alone and recorded in the book.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BenefitKind, MemberSlice, MembershipBenefit, MembershipDecision, OrganizationDetentions,
    OrganizationMemberId, OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace,
    OrganizerChoice, OrganizerConfig, OrganizerCountyWorkplace, OrganizerError, OrganizerInquiry,
    OrganizerInvestigatedWorkplace, OrganizerOutcome, OrganizerPeriodJournal, OrganizerRefusal,
    OrganizerState, OrganizerStrikeTerms, PracticeId, PracticeTargetTag, ResolvedOrganizerPeriod,
};

use super::slices::{HOURS_PER_WORKER, LARGE, PAY_A_HOUSEHOLD, SITE, SMALL, UNIT};
use super::{agitation, organization, slices, support};

/// A workplace of the county the campaign captured: the one the organizer organizes at.
const THERE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x33; 32],
    unit_id: [0x34; 32],
};

/// A second captured workplace of the county, after `THERE` in site order.
const BESIDE: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x66; 32],
    unit_id: [0x67; 32],
};

/// A workplace the campaign did not capture: one outside the county, or one that pays no wage,
/// which the capture leaves out (ADR360 R2).
const NOT_CAPTURED: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [0x44; 32],
    unit_id: [0x45; 32],
};

const OWN: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: SITE,
    unit_id: UNIT,
};

fn county() -> Vec<OrganizerCountyWorkplace> {
    vec![
        OrganizerCountyWorkplace {
            workplace: THERE,
            label: "Wayne County: business_services (3)".to_owned(),
        },
        OrganizerCountyWorkplace {
            workplace: BESIDE,
            label: "Wayne County: energy_utilities (1)".to_owned(),
        },
    ]
}

/// The agitating dues campaign of the slice tests, which captured its county's workplaces.
fn config() -> OrganizerConfig {
    let mut config = slices::config();
    config.county_workplaces = county();
    practice_contract::validate_organizer_config(&config)
        .expect("the campaign captures two workplaces of its county");
    config
}

const fn organize_at(workplace: OrganizerStrikeTerms) -> OrganizerChoice {
    OrganizerChoice::OrganizeAt { workplace }
}

const fn investigate(workplace: OrganizerStrikeTerms) -> OrganizerChoice {
    OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace))
}

fn opening(config: &OrganizerConfig) -> OrganizerState {
    practice_contract::initial_organizer_state(config).expect("the campaign opens")
}

#[test]
fn organize_at_is_admitted_at_a_captured_workplace_and_refused_anywhere_else() {
    let config = config();
    let state = opening(&config);
    for choice in [organize_at(THERE), organize_at(BESIDE)] {
        assert_eq!(
            agitation::refusal(&config, &state, choice),
            None,
            "{choice:?}"
        );
    }
    assert_eq!(
        agitation::refusal(&config, &state, organize_at(NOT_CAPTURED)),
        Some(OrganizerRefusal::NotACountyWorkplace),
        "a workplace outside the county, or one paying no wage, is not on the captured list"
    );
    assert_eq!(
        agitation::refusal(&config, &state, organize_at(OWN)),
        Some(OrganizerRefusal::InvalidCommand),
        "the workplace contact reaches the organization's own workplace"
    );
    // A campaign that invites no slices, or captured no county, cannot organize elsewhere.
    let mut no_dues = config.clone();
    no_dues.dues = None;
    let mut no_county = config.clone();
    no_county.county_workplaces.clear();
    for campaign in [no_dues, no_county] {
        practice_contract::validate_organizer_config(&campaign).expect("a valid campaign");
        assert_eq!(
            agitation::refusal(&campaign, &opening(&campaign), organize_at(THERE)),
            Some(OrganizerRefusal::OrganizeAtUnavailable)
        );
    }
}

#[test]
fn organize_at_files_the_organize_verb_at_its_workplace_and_costs_the_contact_hours() {
    let config = config();
    let state = opening(&config);
    let intent_of = |choice| {
        let commitment = slices::choose(&config, &state, choice);
        practice_contract::organizer_practice_intent(&config, &state, &commitment)
            .expect("an admitted choice binds its intent")
    };
    let there = intent_of(organize_at(THERE));
    practice_contract::validate_practice_intent(&there).expect("the intent is a valid intent");
    assert_eq!(there.practice_id, PracticeId::Organize);
    assert_eq!(there.target.tag, PracticeTargetTag::SocialClass);
    assert!(there.parameters.is_empty(), "the contact carries no figure");
    assert_ne!(
        there.target.identity,
        intent_of(organize_at(BESIDE)).target.identity,
        "each workplace is its own target"
    );
    assert_ne!(
        there.target.identity,
        intent_of(OrganizerChoice::Reinforce).target.identity,
        "and none is the workplace contact's"
    );
    let resolved = slices::period_at(
        &config,
        &state,
        &mut OrganizerPeriodJournal::empty(),
        Some(&slices::choose(&config, &state, organize_at(THERE))),
        &OrganizationWorkplace::none(),
    );
    let receipt = &resolved.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::WorkplaceContactMade);
    assert_eq!(
        receipt.hours_spent, config.contact_hours,
        "the organizer spends a contact's hours"
    );
    assert_eq!(receipt.partner_actor_id, None, "the organizer goes alone");
    assert_eq!(
        receipt.contact_product_id, None,
        "and keeps no partner contact"
    );
}

/// The groups paid a wage at `THERE`: five thousand workers and a thousand.
const POOLS_THERE: [OrganizationPoolFacts; 2] = [
    OrganizationPoolFacts {
        household: LARGE,
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        workers: 5_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
    OrganizationPoolFacts {
        household: SMALL,
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        workers: 1_000,
        hours_per_worker: HOURS_PER_WORKER,
    },
];

fn slice_there(households: u64, invited_period: u64) -> MemberSlice {
    MemberSlice {
        site_id: THERE.site_id,
        unit_id: THERE.unit_id,
        households,
        invited_period,
        apart: None,
    }
}

/// Agitate at the campaign's hex in periods 1 and 2, then organize at `THERE` in period 3 with
/// `shown` the groups the receipts show. Returns period 3 and the journal.
fn organize_after_agitation(
    config: &OrganizerConfig,
    shown: &[OrganizationPoolFacts],
) -> Result<(ResolvedOrganizerPeriod, OrganizerPeriodJournal), OrganizerError> {
    let start = opening(config);
    let mut journal = OrganizerPeriodJournal::empty();
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let quiet = OrganizationWorkplace::none();
    let first = slices::period_at(
        config,
        &start,
        &mut journal,
        Some(&slices::choose(config, &start, agitate)),
        &quiet,
    );
    let second = slices::period_at(
        config,
        &first.state,
        &mut journal,
        Some(&slices::choose(config, &first.state, agitate)),
        &quiet,
    );
    let accepted = slices::choose(config, &second.state, organize_at(THERE));
    let resources = organization::resources(config, 3);
    let practice = practice_contract::resolve_organizer_period_with_time(
        config,
        &second.state,
        &support::facts(3, 160),
        Some(&accepted),
        &resources,
        practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let third = practice_contract::resolve_organization_period(
        config,
        &second.state,
        &journal,
        Some(&accepted),
        practice,
        &resources,
        &[],
        &OrganizationWorkplace {
            pools: shown,
            ..OrganizationWorkplace::none()
        },
        &OrganizationDetentions::none(),
        &[],
    )?;
    journal
        .append(third.journal.clone())
        .expect("the period extends the journal");
    Ok((third, journal))
}

#[test]
fn a_contact_at_a_county_workplace_invites_slices_of_its_groups_by_the_exact_split() {
    let config = config();
    let (third, _) =
        organize_after_agitation(&config, &POOLS_THERE).expect("the organization's period");
    // Four units, faded to three and raised to seven, faded to six before the contact. No bound
    // household is reached: all six go to the groups there by their workers, 5,000 and 1,000,
    // by cumulative floors: five and one.
    assert_eq!(
        slices::invitations(&third),
        vec![
            (LARGE, Some(slice_there(5, 3))),
            (SMALL, Some(slice_there(1, 3))),
        ]
    );
    assert_eq!(
        slices::workplace_readiness(&config, &third.state),
        0,
        "the readiness of the campaign's hex is spent"
    );
    let contact = third
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::WorkplaceContactMade)
        .expect("the contact was made");
    assert!(third
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .invitations
        .iter()
        .all(|row| row.reached_by == contact.receipt_id));
    // The groups of another workplace are not reached: the receipts may show several workplaces'
    // groups (ADR363 R2), and the contact reaches only the named one's, spending nothing where it
    // finds no one.
    let own = [OrganizationPoolFacts {
        site_id: SITE,
        unit_id: UNIT,
        ..POOLS_THERE[0]
    }];
    let (elsewhere, _) = organize_after_agitation(&config, &own).expect("the period resolves");
    assert_eq!(slices::invitations(&elsewhere), vec![]);
    assert_eq!(slices::workplace_readiness(&config, &elsewhere.state), 6);
}

#[test]
fn a_contact_at_a_county_workplace_without_readiness_invites_no_one() {
    let config = config();
    let state = opening(&config);
    let resolved = slices::period_at(
        &config,
        &state,
        &mut OrganizerPeriodJournal::empty(),
        Some(&slices::choose(&config, &state, organize_at(THERE))),
        &OrganizationWorkplace {
            pools: &POOLS_THERE,
            ..OrganizationWorkplace::none()
        },
    );
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::WorkplaceContactMade
    );
    assert!(
        slices::invitations(&resolved).is_empty(),
        "readiness is what reaches the households of a workplace"
    );
}

#[test]
fn a_slice_that_joins_at_a_county_workplace_makes_it_a_place_to_call() {
    let config = config();
    let (third, mut journal) =
        organize_after_agitation(&config, &POOLS_THERE).expect("the organization's period");
    let pay = 5 * PAY_A_HOUSEHOLD;
    let invited = |household, slice: &MemberSlice, offered: Option<i128>| OrganizationSliceFacts {
        member: OrganizationMemberId::derive_slice(organization::ORGANIZATION, household, slice),
        pay_per_period_micros: pay,
        offered: offered.map(|money_micros| MembershipBenefit {
            source_receipt: [0x71; 32],
            period: 5,
            kind: BenefitKind::StrikePay,
            money_micros,
        }),
        asked_rise_micros_per_hour: None,
        demand_step_micros_per_hour: None,
        off_the_job: None,
        contact_free_hours: 0,
    };
    let facts = [
        invited(
            LARGE,
            &slice_there(5, 3),
            Some(slices::year_of_dues(pay) + 1),
        ),
        invited(SMALL, &slice_there(1, 3), None),
    ];
    // The organizer agitates at the campaign's hex again while the invited slices decide, so the
    // hex holds readiness for a call.
    let agitate = OrganizerChoice::Agitate {
        site: agitation::HEXAGON,
    };
    let fourth = slices::period_at(
        &config,
        &third.state,
        &mut journal,
        Some(&slices::choose(&config, &third.state, agitate)),
        &OrganizationWorkplace {
            pools: &[],
            slices: &facts,
            strike_pay: &[],
            walked_out: &[],
            care: &[],
        },
    );
    let decided: Vec<_> = fourth
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .membership
        .iter()
        .map(|row| (row.household, row.decision))
        .collect();
    assert_eq!(
        decided,
        vec![
            (LARGE, MembershipDecision::Join),
            (SMALL, MembershipDecision::Decline)
        ]
    );
    assert_eq!(
        practice_contract::strike_workplaces(&config, &fourth.state),
        vec![OWN, THERE],
        "a member works there now"
    );
    assert_eq!(
        agitation::refusal(
            &config,
            &fourth.state,
            OrganizerChoice::CallStrike {
                asked_steps: 1,
                workplace: Some(THERE),
            },
        ),
        None
    );
    assert_eq!(
        agitation::refusal(
            &config,
            &fourth.state,
            OrganizerChoice::CallStrike {
                asked_steps: 1,
                workplace: Some(BESIDE),
            },
        ),
        Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers),
        "organizing there invited no one, so no member works there"
    );
}

#[test]
fn a_question_about_a_county_workplace_is_asked_alone_and_recorded_in_the_book() {
    let config = config();
    let state = opening(&config);
    assert_eq!(
        agitation::refusal(&config, &state, investigate(NOT_CAPTURED)),
        Some(OrganizerRefusal::NotACountyWorkplace)
    );
    assert_eq!(
        agitation::refusal(&config, &state, investigate(OWN)),
        Some(OrganizerRefusal::InvalidCommand),
        "the organization's own workplace is asked about by its own questions"
    );
    let commitment = slices::choose(&config, &state, investigate(THERE));
    let intent = practice_contract::organizer_practice_intent(&config, &state, &commitment)
        .expect("the question binds its intent");
    practice_contract::validate_practice_intent(&intent).expect("the intent is a valid intent");
    assert_eq!(intent.practice_id, PracticeId::Investigate);
    assert_eq!(intent.target.tag, PracticeTargetTag::Facility);
    assert_eq!(intent.parameters[0].value_bytes, vec![3]);
    let mut journal = OrganizerPeriodJournal::empty();
    let quiet = OrganizationWorkplace::none();
    let first = slices::period_at(&config, &state, &mut journal, Some(&commitment), &quiet);
    let receipt = &first.journal.receipts[0];
    assert_eq!(receipt.outcome, OrganizerOutcome::WorkplaceInvestigated);
    assert_eq!(receipt.hours_spent, config.inquiry_hours);
    assert_eq!(receipt.partner_actor_id, None, "the organizer asks alone");
    assert!(
        receipt.observation_ids.is_empty(),
        "no partner reports on another workplace"
    );
    let investigated = |state: &OrganizerState| {
        state
            .organization
            .as_ref()
            .expect("the book")
            .investigated_workplaces
            .clone()
    };
    assert_eq!(
        investigated(&first.state),
        vec![OrganizerInvestigatedWorkplace {
            workplace: THERE,
            period: 1,
        }]
    );
    // Asked about again two periods later, with the second workplace between: each is kept once,
    // in site order, with the last period it was asked about.
    let second = slices::period_at(
        &config,
        &first.state,
        &mut journal,
        Some(&slices::choose(&config, &first.state, investigate(BESIDE))),
        &quiet,
    );
    let third = slices::period_at(
        &config,
        &second.state,
        &mut journal,
        Some(&slices::choose(&config, &second.state, investigate(THERE))),
        &quiet,
    );
    let kept = vec![
        OrganizerInvestigatedWorkplace {
            workplace: THERE,
            period: 3,
        },
        OrganizerInvestigatedWorkplace {
            workplace: BESIDE,
            period: 2,
        },
    ];
    assert_eq!(investigated(&third.state), kept);
    let view = practice_contract::organizer_view(
        &config,
        &third.state,
        &journal,
        config.controlled_actor_id,
    )
    .expect("the view of the period");
    assert_eq!(view.county_workplaces, county());
    assert_eq!(view.investigated_workplaces, kept);
}

#[test]
fn the_captured_county_is_canonical_and_an_empty_list_keeps_the_old_bytes() {
    let config = config();
    let refused = |county: Vec<OrganizerCountyWorkplace>| {
        let mut wrong = config.clone();
        wrong.county_workplaces = county;
        practice_contract::validate_organizer_config(&wrong)
    };
    let row = |workplace, label: &str| OrganizerCountyWorkplace {
        workplace,
        label: label.to_owned(),
    };
    for county in [
        vec![row(OWN, "Wayne County: own")],
        vec![row(BESIDE, "b"), row(THERE, "a")],
        vec![row(THERE, "a"), row(THERE, "a")],
        vec![row(THERE, "")],
        vec![row(
            OrganizerStrikeTerms {
                site_id: [0; 32],
                ..THERE
            },
            "a",
        )],
    ] {
        assert_eq!(
            refused(county.clone()),
            Err(OrganizerError::InvalidConfig),
            "{county:?}"
        );
    }
    let mut no_call = config.clone();
    no_call.strike = None;
    no_call.dues = None;
    assert_eq!(
        practice_contract::validate_organizer_config(&no_call),
        Err(OrganizerError::InvalidConfig),
        "a campaign that offers no call captures no county"
    );
    // The book keeps only captured workplaces, in order, investigated no later than its period.
    let mut later = opening(&config);
    later.period = 2;
    let with_rows = |rows: Vec<(OrganizerStrikeTerms, u64)>| {
        let mut state = later.clone();
        state
            .organization
            .as_mut()
            .expect("the book")
            .investigated_workplaces = rows
            .into_iter()
            .map(|(workplace, period)| OrganizerInvestigatedWorkplace { workplace, period })
            .collect();
        practice_contract::validate_organizer_pair(&config, &state)
    };
    with_rows(vec![(THERE, 2), (BESIDE, 1)]).expect("a book may keep what it investigated");
    for rows in [
        vec![(NOT_CAPTURED, 1)],
        vec![(THERE, 3)],
        vec![(BESIDE, 1), (THERE, 1)],
        vec![(THERE, 1), (THERE, 2)],
    ] {
        assert_eq!(
            with_rows(rows.clone()),
            Err(OrganizerError::InvalidState),
            "{rows:?}"
        );
    }
    // A campaign without a county list and a book with no workplace investigated keep the bytes
    // they had before ADR360.
    let mut plain = config.clone();
    plain.county_workplaces.clear();
    assert!(!serde_json::to_string(&plain)
        .expect("encodes")
        .contains("county_workplaces"));
    assert!(!serde_json::to_string(&opening(&plain))
        .expect("encodes")
        .contains("investigated_workplaces"));
}
