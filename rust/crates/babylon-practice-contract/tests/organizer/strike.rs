//! The organization's call to stop at its workplace (PF10): a call costs the organizer's hours, writes what is
//! asked as the organization's own record, and stands until it is withdrawn.

use super::{agitation, aid, support};
use babylon_practice_contract::{
    AgitationBook, OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerInquiry,
    OrganizerOutcome, OrganizerPeriodJournal, OrganizerRefusal, OrganizerState,
    OrganizerStrikeCall, OrganizerStrikeNotice, OrganizerStrikeTerms, PracticeId, PracticeIntent,
    PracticeTargetTag, ResolvedOrganizerPeriod, ORGANIZER_MAX_ASKED_STEPS,
};

const TERMS: OrganizerStrikeTerms = OrganizerStrikeTerms {
    site_id: [21; 32],
    unit_id: [22; 32],
};

fn call(asked_steps: u16) -> OrganizerChoice {
    OrganizerChoice::CallStrike {
        asked_steps,
        workplace: None,
    }
}

fn at_period(period: u64) -> (OrganizerConfig, OrganizerState) {
    let mut config = aid::captured();
    config.strike = Some(TERMS);
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    state.period = period;
    (config, state)
}

fn standing(period: u64) -> (OrganizerConfig, OrganizerState) {
    let (config, mut state) = at_period(period);
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: period,
        workplace: None,
        line: None,
    });
    (config, state)
}

fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    babylon_practice_contract::preview_organizer(
        config,
        state,
        &support::command(config, state, choice),
    )
    .expect("the choice previews")
    .refusal
}

fn resolve(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
    available: u64,
) -> ResolvedOrganizerPeriod {
    let commitment = babylon_practice_contract::admit_organizer(
        config,
        state,
        &support::command(config, state, choice),
    )
    .expect("the choice is admitted");
    let mut time = aid::time(config, 201, available);
    time.period = state.period + 1;
    babylon_practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(state.period + 1, 160),
        Some(&commitment),
        &time,
        babylon_practice_contract::OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the choice resolves")
}

fn intent(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> PracticeIntent {
    let commitment = babylon_practice_contract::admit_organizer(
        config,
        state,
        &support::command(config, state, choice),
    )
    .expect("the choice is admitted");
    babylon_practice_contract::organizer_practice_intent(config, state, &commitment)
        .expect("the choice has an intent")
}

#[test]
fn a_call_costs_the_contact_hours_and_writes_what_is_asked_as_the_organizations_record() {
    let (config, state) = at_period(3);
    let preview = babylon_practice_contract::preview_organizer(
        &config,
        &state,
        &support::command(&config, &state, call(2)),
    )
    .expect("the call previews");
    assert_eq!(
        (
            preview.refusal,
            preview.required_hours,
            preview.resolves_period
        ),
        (None, config.contact_hours, 4)
    );
    assert!(preview.replaces_standing_work);
    let resolved = resolve(&config, &state, call(2), 16);
    let [receipt] = resolved.journal.receipts.as_slice() else {
        panic!("the call replaces the standing routine, so one receipt is written");
    };
    assert_eq!(
        (receipt.choice, receipt.outcome, receipt.hours_spent),
        (
            call(2),
            OrganizerOutcome::StrikeCalled,
            config.contact_hours
        )
    );
    assert_eq!(
        resolved.state.strike_call,
        Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 4,
            workplace: None,
            line: None,
        })
    );
    babylon_practice_contract::validate_organizer_receipt(receipt).expect("the receipt holds");
}

#[test]
fn a_call_without_the_hours_is_insufficient_time_and_puts_nothing() {
    let (config, state) = at_period(3);
    let resolved = resolve(&config, &state, call(1), 4);
    assert_eq!(
        (
            resolved.journal.receipts[0].outcome,
            resolved.journal.receipts[0].hours_spent
        ),
        (OrganizerOutcome::InsufficientTime, 0)
    );
    assert_eq!(resolved.state.strike_call, None);
}

#[test]
fn the_steps_asked_run_from_one_to_the_designed_most() {
    let (config, state) = at_period(3);
    assert_eq!(
        ORGANIZER_MAX_ASKED_STEPS, 8,
        "the Director's ruling of 2026-12-09: up to eight steps, 20% at 250 basis points a step"
    );
    for steps in 1..=ORGANIZER_MAX_ASKED_STEPS {
        assert_eq!(refusal(&config, &state, call(steps)), None);
    }
    for steps in [0, ORGANIZER_MAX_ASKED_STEPS + 1] {
        assert_eq!(
            refusal(&config, &state, call(steps)),
            Some(OrganizerRefusal::InvalidCommand)
        );
    }
}

#[test]
fn a_campaign_that_does_not_weigh_the_pay_fight_offers_no_call_and_keeps_its_bytes() {
    let config = aid::captured();
    assert_eq!(config.strike, None);
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    state.period = 3;
    assert_eq!(
        refusal(&config, &state, call(1)),
        Some(OrganizerRefusal::StrikeUnavailable)
    );
    assert_eq!(
        refusal(&config, &state, OrganizerChoice::WithdrawStrike),
        Some(OrganizerRefusal::StrikeUnavailable)
    );
    let config_bytes =
        babylon_practice_contract::encode_organizer_config(&config).expect("the config's bytes");
    let state_bytes =
        babylon_practice_contract::encode_organizer_state(&state).expect("the state's bytes");
    for bytes in [&config_bytes, &state_bytes] {
        assert!(
            !bytes.windows(6).any(|window| window == b"strike"),
            "no field of the call is written where there is none"
        );
    }
}

#[test]
fn dues_are_written_only_by_a_campaign_that_weighs_the_pay_fight_and_keeps_an_account() {
    use babylon_practice_contract::{OrganizerDuesTerms, OrganizerError};
    let plain = aid::captured();
    assert_eq!(plain.dues, None);
    let bytes = babylon_practice_contract::encode_organizer_config(&plain).expect("the bytes");
    assert!(
        !bytes.windows(7).any(|window| window == b"\"dues\":"),
        "no field of the dues is written where there are none"
    );
    let mut config = aid::captured_collection();
    config.strike = Some(TERMS);
    config.dues = Some(OrganizerDuesTerms { share_bps: 200 });
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&config),
        Ok(())
    );
    let read = babylon_practice_contract::decode_organizer_config(
        &babylon_practice_contract::encode_organizer_config(&config).expect("the bytes"),
    )
    .expect("the config reads back");
    assert_eq!(read.dues, Some(OrganizerDuesTerms { share_bps: 200 }));
    for share_bps in [0, 10_001] {
        let mut out_of_range = config.clone();
        out_of_range.dues = Some(OrganizerDuesTerms { share_bps });
        assert_eq!(
            babylon_practice_contract::validate_organizer_config(&out_of_range),
            Err(OrganizerError::InvalidConfig),
            "a share of {share_bps} basis points"
        );
    }
    let mut unweighed = config.clone();
    unweighed.strike = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&unweighed),
        Err(OrganizerError::InvalidConfig),
        "the weighings order the dues: a campaign that does not weigh takes none"
    );
    let mut no_account = config;
    no_account.collection = None;
    no_account.agitation = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&no_account),
        Err(OrganizerError::InvalidConfig),
        "the dues are paid into the organization's account: a campaign without one takes none"
    );
    no_account.dues = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_config(&no_account),
        Ok(()),
        "and only the dues refuse it"
    );
}

#[test]
fn one_call_stands_at_a_time_and_a_withdrawal_ends_it_for_no_hours() {
    let (config, state) = standing(5);
    assert_eq!(
        refusal(&config, &state, call(1)),
        Some(OrganizerRefusal::StrikeAlreadyCalled)
    );
    let preview = babylon_practice_contract::preview_organizer(
        &config,
        &state,
        &support::command(&config, &state, OrganizerChoice::WithdrawStrike),
    )
    .expect("the withdrawal previews");
    assert_eq!((preview.refusal, preview.required_hours), (None, 0));
    assert!(!preview.replaces_standing_work);
    let resolved = resolve(&config, &state, OrganizerChoice::WithdrawStrike, 16);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::StrikeWithdrawn
    );
    assert_eq!(resolved.journal.receipts[0].hours_spent, 0);
    assert_eq!(resolved.state.strike_call, None);
    let (config, state) = at_period(5);
    assert_eq!(
        refusal(&config, &state, OrganizerChoice::WithdrawStrike),
        Some(OrganizerRefusal::NoStrikeCalled)
    );
}

#[test]
fn a_call_stands_across_periods_it_does_not_resolve() {
    let (config, state) = standing(5);
    let resolved = resolve(
        &config,
        &state,
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
        16,
    );
    assert_eq!(resolved.state.strike_call, state.strike_call);
}

#[test]
fn the_call_targets_the_labor_process_and_carries_no_figure() {
    let (config, state) = at_period(3);
    let one = intent(&config, &state, call(1));
    let three = intent(&config, &state, call(3));
    assert_eq!(one.practice_id, PracticeId::Strike);
    assert_eq!(one.target.tag, PracticeTargetTag::LaborProcess);
    assert_eq!(one.target.identity.as_bytes(), config.workplace_process_id);
    assert!(
        one.parameters.is_empty() && three.parameters.is_empty(),
        "what is asked is the organization's record, not the call's"
    );
    babylon_practice_contract::validate_practice_intent(&one).expect("the call is a strike");
    let (config, state) = standing(5);
    let withdrawal = intent(&config, &state, OrganizerChoice::WithdrawStrike);
    assert_eq!(
        (withdrawal.practice_id, withdrawal.target.tag),
        (PracticeId::Organize, PracticeTargetTag::Organization)
    );
    assert_eq!(withdrawal.parameters[0].value_bytes, [3]);
    babylon_practice_contract::validate_practice_intent(&withdrawal)
        .expect("the withdrawal stops what stands");
}

#[test]
fn a_standing_call_needs_the_terms_and_a_step_in_range() {
    let (config, state) = standing(5);
    babylon_practice_contract::validate_organizer_pair(&config, &state).expect("it holds");
    let mut without = config.clone();
    without.strike = None;
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&without, &state),
        Err(OrganizerError::InvalidState)
    );
    let mut wide = state.clone();
    wide.strike_call = Some(OrganizerStrikeCall {
        asked_steps: ORGANIZER_MAX_ASKED_STEPS + 1,
        called_period: 5,
        workplace: None,
        line: None,
    });
    assert_eq!(
        babylon_practice_contract::validate_organizer_state(&wide),
        Err(OrganizerError::InvalidState)
    );
    let mut later = state;
    later.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 1,
        called_period: 6,
        workplace: None,
        line: None,
    });
    assert_eq!(
        babylon_practice_contract::validate_organizer_state(&later),
        Err(OrganizerError::InvalidState)
    );
}

#[test]
fn the_view_shows_the_call_the_campaign_offers_and_the_call_that_stands() {
    let view =
        |config: &OrganizerConfig, state: &OrganizerState, journal: &OrganizerPeriodJournal| {
            babylon_practice_contract::organizer_view(
                config,
                state,
                journal,
                config.controlled_actor_id,
            )
            .expect("the organizer's view")
        };
    let (config, state) = at_period(0);
    let mut journal = OrganizerPeriodJournal::empty();
    assert_eq!(
        view(&config, &state, &journal).strike,
        Some(OrganizerStrikeNotice {
            call: None,
            pay: None,
            fund: None,
        }),
        "a campaign that weighs the pay fight offers the call"
    );
    let resolved = resolve(&config, &state, call(2), 16);
    journal
        .append(resolved.journal.clone())
        .expect("the period is journaled");
    assert_eq!(
        view(&config, &resolved.state, &journal).strike,
        Some(OrganizerStrikeNotice {
            call: Some(OrganizerStrikeCall {
                asked_steps: 2,
                called_period: 1,
                workplace: None,
                line: None,
            }),
            pay: None,
            fund: None,
        }),
        "the organization sees what it asked"
    );
    let mut dues = aid::captured_collection();
    dues.strike = Some(TERMS);
    dues.dues = Some(babylon_practice_contract::OrganizerDuesTerms { share_bps: 200 });
    let state =
        babylon_practice_contract::initial_organizer_state(&dues).expect("the campaign opens");
    assert_eq!(
        view(&dues, &state, &OrganizerPeriodJournal::empty())
            .strike
            .and_then(|notice| notice.fund),
        Some(babylon_practice_contract::OrganizerStrikeFund {
            dues_share_bps: Some(200),
            flows: None,
            closed: None,
        }),
        "the notice names the share of pay the members' dues take; the world discloses the money"
    );
    let mut config = aid::captured();
    config.strike = None;
    let state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let shown = view(&config, &state, &OrganizerPeriodJournal::empty());
    assert_eq!(shown.strike, None, "no terms, no call");
    assert!(
        !serde_json::to_string(&shown)
            .expect("the view serializes")
            .contains("strike"),
        "a view without the call keeps its bytes"
    );
}

/// A campaign that weighs the pay fight and has agitation terms, at `period`, after `acts` acts of
/// agitation at the workplace's hex that nothing has yet faded.
fn ready(period: u64, acts: usize) -> (OrganizerConfig, OrganizerState) {
    let mut config = agitation::agitating();
    config.strike = Some(TERMS);
    let mut state = agitation::at_period(&config, period);
    let mut book = AgitationBook::default();
    for _ in 0..acts {
        book.agitate(
            agitation::cell(agitation::HEXAGON),
            agitation::class(&config),
        );
    }
    state.agitation = Some(book);
    babylon_practice_contract::validate_organizer_pair(&config, &state).expect("the pair holds");
    (config, state)
}

fn workplace_readiness(config: &OrganizerConfig, state: &OrganizerState) -> u32 {
    state
        .agitation
        .as_ref()
        .expect("the campaign keeps a stock of readiness")
        .units(
            agitation::cell(agitation::HEXAGON),
            agitation::class(config),
        )
}

#[test]
fn a_call_where_nobody_agitated_is_refused_for_want_of_readiness() {
    let (config, state) = ready(3, 0);
    for steps in 1..=ORGANIZER_MAX_ASKED_STEPS {
        assert_eq!(
            refusal(&config, &state, call(steps)),
            Some(OrganizerRefusal::ReadinessShort)
        );
    }
    assert_eq!(
        babylon_practice_contract::admit_organizer(
            &config,
            &state,
            &support::command(&config, &state, call(1)),
        ),
        Err(OrganizerError::Refused(OrganizerRefusal::ReadinessShort))
    );
}

#[test]
fn a_call_needs_a_unit_of_readiness_a_step_asked_once_the_period_has_faded_the_stock() {
    // One act leaves four units. The call resolves next period, after the stock fades to three.
    let (config, state) = ready(3, 1);
    assert_eq!(workplace_readiness(&config, &state), 4);
    for steps in 1..=3 {
        assert_eq!(refusal(&config, &state, call(steps)), None);
    }
    for steps in 4..=ORGANIZER_MAX_ASKED_STEPS {
        assert_eq!(
            refusal(&config, &state, call(steps)),
            Some(OrganizerRefusal::ReadinessShort)
        );
    }
    // A full stock of sixteen fades to twelve: the designed most can be asked.
    let (config, state) = ready(3, 4);
    assert_eq!(
        refusal(&config, &state, call(ORGANIZER_MAX_ASKED_STEPS)),
        None
    );
}

#[test]
fn a_call_spends_the_readiness_it_needed() {
    let (config, state) = ready(3, 1);
    let resolved = resolve(&config, &state, call(2), 16);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::StrikeCalled
    );
    assert_eq!(
        resolved.state.strike_call,
        Some(OrganizerStrikeCall {
            asked_steps: 2,
            called_period: 4,
            workplace: None,
            line: None,
        })
    );
    assert_eq!(
        workplace_readiness(&config, &resolved.state),
        1,
        "four units faded to three and the call used two"
    );
    let (config, state) = ready(3, 1);
    let resolved = resolve(&config, &state, call(3), 16);
    assert_eq!(
        workplace_readiness(&config, &resolved.state),
        0,
        "a call for all that stands leaves nothing"
    );
}

#[test]
fn a_call_without_the_hours_puts_nothing_and_spends_no_readiness() {
    let (config, state) = ready(3, 1);
    let resolved = resolve(&config, &state, call(2), 4);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::InsufficientTime
    );
    assert_eq!(resolved.state.strike_call, None);
    assert_eq!(
        workplace_readiness(&config, &resolved.state),
        3,
        "the stock only faded"
    );
}

#[test]
fn readiness_at_another_hex_does_not_carry_a_call_at_the_workplace() {
    let (config, mut state) = ready(3, 0);
    let mut book = AgitationBook::default();
    for _ in 0..4 {
        book.agitate(
            agitation::cell(agitation::terms().neighbourhood_cell),
            agitation::class(&config),
        );
    }
    state.agitation = Some(book);
    assert_eq!(
        refusal(&config, &state, call(1)),
        Some(OrganizerRefusal::ReadinessShort)
    );
}

#[test]
fn the_other_refusals_of_a_call_come_before_readiness_and_a_withdrawal_needs_none() {
    let (config, mut state) = ready(5, 0);
    for steps in [0, ORGANIZER_MAX_ASKED_STEPS + 1] {
        assert_eq!(
            refusal(&config, &state, call(steps)),
            Some(OrganizerRefusal::InvalidCommand)
        );
    }
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: 5,
        workplace: None,
        line: None,
    });
    assert_eq!(
        refusal(&config, &state, call(1)),
        Some(OrganizerRefusal::StrikeAlreadyCalled)
    );
    assert_eq!(
        refusal(&config, &state, OrganizerChoice::WithdrawStrike),
        None
    );
}

#[test]
fn a_campaign_without_agitation_terms_calls_without_readiness_as_before() {
    let (config, state) = at_period(3);
    assert_eq!((config.agitation, &state.agitation), (None, &None));
    for steps in 1..=ORGANIZER_MAX_ASKED_STEPS {
        assert_eq!(refusal(&config, &state, call(steps)), None);
    }
    let resolved = resolve(&config, &state, call(ORGANIZER_MAX_ASKED_STEPS), 16);
    assert_eq!(
        resolved.journal.receipts[0].outcome,
        OrganizerOutcome::StrikeCalled
    );
    assert_eq!(resolved.state.agitation, None);
}

/// What the fund took and paid in the period that closed is the world's to disclose (PER-403): a fund without
/// it keeps its bytes, and one with it carries exact money both ways.
#[test]
fn the_fund_carries_what_the_closed_period_took_and_paid_only_where_the_world_discloses_it() {
    use babylon_practice_contract::{OrganizerStrikeFund, OrganizerStrikeFundClosed};
    let silent = OrganizerStrikeFund {
        dues_share_bps: Some(200),
        flows: None,
        closed: None,
    };
    assert_eq!(
        serde_json::to_string(&silent).expect("the fund serializes"),
        r#"{"dues_share_bps":200}"#,
        "a fund the world has not read the receipts for keeps its bytes"
    );
    let disclosed = OrganizerStrikeFund {
        closed: Some(OrganizerStrikeFundClosed {
            period: 7,
            dues_households: 3,
            dues_micros: 12_500_000,
            strike_pay_households: 2,
            strike_pay_micros: 3_100_000_000,
        }),
        ..silent
    };
    let wire = serde_json::to_string(&disclosed).expect("the fund serializes");
    assert_eq!(
        wire,
        r#"{"dues_share_bps":200,"closed":{"period":7,"dues_households":3,"dues_micros":"12500000","strike_pay_households":2,"strike_pay_micros":"3100000000"}}"#
    );
    assert_eq!(
        serde_json::from_str::<OrganizerStrikeFund>(&wire).expect("the fund reads back"),
        disclosed
    );
    assert!(
        serde_json::from_str::<OrganizerStrikeFund>(&wire.replace("\"12500000\"", "\"-1\""))
            .is_err(),
        "dues below nothing are refused"
    );
}
