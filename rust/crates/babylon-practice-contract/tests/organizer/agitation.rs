//! Agitation's readiness (PER-56, T4): a fading stock a hex and a target class, raised at the site and its
//! immediate H3 neighbours and nowhere else.

use super::{aid, support};
use babylon_kernel::content_digest;
use babylon_kernel::H3CellId;
use babylon_practice_contract::{
    AgitationBook, OrganizerAgitationNotice, OrganizerAgitationTerms, OrganizerChoice,
    OrganizerConfig, OrganizerError, OrganizerMaterialSupport, OrganizerOrganizationTerms,
    OrganizerOutcome, OrganizerPeriodJournal, OrganizerRefusal, OrganizerState,
    OrganizerStrikeCall, OrganizerStrikeTerms, OrganizerView, PracticeId, PracticeTargetTag,
    ResolvedOrganizerPeriod, AGITATION_FADE_DIVISOR, AGITATION_NEIGHBOUR_UNITS,
    AGITATION_READINESS_CAP, AGITATION_SITE_UNITS,
};

/// An ordinary resolution-7 cell, with six neighbours.
pub(crate) const HEXAGON: u64 = 0x0872_8308_28ff_ffff;
/// The resolution-7 pentagon of base cell 4, with five neighbours.
const PENTAGON: u64 = 0x0870_8000_00ff_ffff;
pub(crate) const TARGET: [u8; 32] = [7; 32];
const OTHER_TARGET: [u8; 32] = [8; 32];

pub(crate) fn cell(raw: u64) -> H3CellId {
    H3CellId::try_from(raw).expect("the fixture is a valid H3 cell")
}

fn agitated(site: u64, times: usize) -> AgitationBook {
    let mut book = AgitationBook::default();
    for _ in 0..times {
        book.agitate(cell(site), TARGET);
    }
    book
}

fn assert_reaches_the_site_and_its_ring_only(site: u64, neighbours: usize) {
    let site = cell(site);
    let book = agitated(site.as_u64(), 1);
    let ring = site.immediate_neighbours();
    assert_eq!(ring.len(), neighbours);
    assert_eq!(book.units(site, TARGET), AGITATION_SITE_UNITS);
    for neighbour in ring.iter() {
        assert_eq!(book.units(neighbour, TARGET), AGITATION_NEIGHBOUR_UNITS);
    }
    // No other hex: the rows are exactly the site and its ring, so the second ring holds nothing.
    assert_eq!(book.rows().len(), neighbours + 1);
    for neighbour in ring.iter() {
        for second in neighbour.immediate_neighbours().iter() {
            if second != site && !site.is_immediate_neighbour(second) {
                assert_eq!(book.units(second, TARGET), 0);
            }
        }
    }
    assert_eq!(book.units(site, OTHER_TARGET), 0);
}

#[test]
fn t4_agitation_reaches_the_site_and_its_six_neighbours_and_no_other_hex() {
    assert_reaches_the_site_and_its_ring_only(HEXAGON, 6);
}

#[test]
fn t4_agitation_at_a_pentagon_reaches_its_five_neighbours_and_no_other_hex() {
    assert_reaches_the_site_and_its_ring_only(PENTAGON, 5);
}

#[test]
fn the_site_gains_more_than_a_neighbour() {
    const { assert!(AGITATION_SITE_UNITS > AGITATION_NEIGHBOUR_UNITS) };
    const { assert!(AGITATION_NEIGHBOUR_UNITS > 0) };
}

#[test]
fn readiness_fades_each_period_and_a_row_that_reaches_zero_is_dropped() {
    let mut book = agitated(HEXAGON, 1);
    book.fade();
    assert_eq!(
        book.units(cell(HEXAGON), TARGET),
        AGITATION_SITE_UNITS - (AGITATION_SITE_UNITS / AGITATION_FADE_DIVISOR).max(1)
    );
    // A neighbour held one unit: it is gone, and so is its row.
    assert_eq!(book.rows().len(), 1);
    let mut periods = 1;
    while !book.rows().is_empty() {
        book.fade();
        periods += 1;
        assert!(
            periods <= AGITATION_READINESS_CAP,
            "a stock always fades out"
        );
    }
    assert_eq!(book, AgitationBook::default());
}

#[test]
fn a_large_stock_fades_by_its_share_and_a_small_one_by_one_unit() {
    let mut book = agitated(HEXAGON, 8);
    assert_eq!(book.units(cell(HEXAGON), TARGET), AGITATION_READINESS_CAP);
    book.fade();
    assert_eq!(
        book.units(cell(HEXAGON), TARGET),
        AGITATION_READINESS_CAP - AGITATION_READINESS_CAP / AGITATION_FADE_DIVISOR
    );
}

#[test]
fn readiness_saturates_at_the_cap() {
    let book = agitated(HEXAGON, 64);
    assert!(book
        .rows()
        .iter()
        .all(|row| row.units == AGITATION_READINESS_CAP));
    assert_eq!(book.rows().len(), 7);
}

#[test]
fn rows_stay_sorted_by_cell_then_target_whatever_the_order_of_the_acts() {
    let ring = cell(HEXAGON).immediate_neighbours();
    let far = ring.as_slice()[0];
    let mut one = AgitationBook::default();
    one.agitate(cell(HEXAGON), OTHER_TARGET);
    one.agitate(far, TARGET);
    one.agitate(cell(HEXAGON), TARGET);
    let mut other = AgitationBook::default();
    other.agitate(cell(HEXAGON), TARGET);
    other.agitate(far, TARGET);
    other.agitate(cell(HEXAGON), OTHER_TARGET);
    assert_eq!(one, other);
    assert!(one
        .rows()
        .windows(2)
        .all(|pair| (pair[0].cell, pair[0].target) < (pair[1].cell, pair[1].target)));
    assert!(one.is_canonical());
}

#[test]
fn a_spend_debits_only_a_stock_that_holds_enough() {
    let mut book = agitated(HEXAGON, 1);
    assert!(!book.spend(cell(HEXAGON), TARGET, AGITATION_SITE_UNITS + 1));
    assert!(!book.spend(cell(HEXAGON), OTHER_TARGET, 1));
    assert_eq!(book, agitated(HEXAGON, 1));
    assert!(book.spend(cell(HEXAGON), TARGET, 1));
    assert_eq!(book.units(cell(HEXAGON), TARGET), AGITATION_SITE_UNITS - 1);
    assert!(book.spend(cell(HEXAGON), TARGET, AGITATION_SITE_UNITS - 1));
    assert_eq!(book.units(cell(HEXAGON), TARGET), 0);
    assert_eq!(book.rows().len(), 6, "a spent-out row is dropped");
}

#[test]
fn a_book_with_a_zero_row_an_unsorted_row_or_an_invalid_cell_does_not_decode_as_canonical() {
    let row =
        |cell: u64, units: u32| format!(r#"{{"cell":{cell},"target":{TARGET:?},"units":{units}}}"#);
    let book = |rows: &[String]| {
        serde_json::from_str::<AgitationBook>(&format!(r#"{{"rows":[{}]}}"#, rows.join(",")))
            .expect("the book's shape decodes")
    };
    let ring = cell(HEXAGON).immediate_neighbours();
    let (low, high) = (ring.as_slice()[0].as_u64(), ring.as_slice()[1].as_u64());
    assert!(book(&[row(low, 1), row(high, 2)]).is_canonical());
    assert!(!book(&[row(high, 1), row(low, 2)]).is_canonical());
    assert!(!book(&[row(low, 1), row(low, 2)]).is_canonical());
    assert!(!book(&[row(low, 0)]).is_canonical());
    assert!(!book(&[row(low, AGITATION_READINESS_CAP + 1)]).is_canonical());
    assert!(!book(&[row(1, 1)]).is_canonical());
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").expect("a string takes every write");
        out
    })
}

/// The campaigns that existed before agitation: fixed time, household time, and household time with a
/// strike site, an organization book and a call standing.
fn campaigns_without_agitation() -> Vec<(OrganizerConfig, OrganizerState)> {
    let mut rich = aid::captured();
    rich.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    rich.organization = Some(OrganizerOrganizationTerms {
        care: None,
        member_hours_cap: 16,
        member_assignment_hours: 2,
        struggle_hours_per_item: 3,
        split_threshold: 2,
        member_contact_hours: 0,
        member_hours_most: 0,
        member_contact_cost_hours: 0,
        common_land_hours: 0,
    });
    [support::config(), aid::captured(), rich]
        .into_iter()
        .map(|config| {
            let mut state = babylon_practice_contract::initial_organizer_state(&config)
                .expect("the campaign opens");
            if config.strike.is_some() {
                state.strike_call = Some(OrganizerStrikeCall {
                    asked_steps: 2,
                    called_period: 0,
                    workplace: None,
                    line: None,
                });
            }
            (config, state)
        })
        .collect()
}

/// SHA-256 of the JSON of each campaign's config and state, taken before the config and the state learned
/// of agitation. A campaign without agitation terms must keep them.
const BYTES_BEFORE_AGITATION: [(&str, &str); 3] = [
    (
        "5eb1b59fa6b895959553739306ade6cea3c55ae526058cab0c0b975f328866af",
        "d18be60eb85b691b99d52fecea31da63b3d54dfe0bc8b17483fa916972a08819",
    ),
    (
        "ad7edba4e28e7af5f0454425265b7d448765febdea3b0c53bcb130385bae3262",
        "d18be60eb85b691b99d52fecea31da63b3d54dfe0bc8b17483fa916972a08819",
    ),
    (
        // ADR348 deleted the organization terms' flat dues, so this config's bytes moved.
        "96c7f3087cc4c8670b72cd32685e6991e81ca7917c1de61557d415b7ff00a242",
        "5a0f9121fcd36278ff25b569dc724e26405d76538c749a3039ba61d2e9d02b2e",
    ),
];

#[test]
fn a_config_and_a_state_without_agitation_keep_the_bytes_they_had_before_it() {
    let digests: Vec<_> = campaigns_without_agitation()
        .iter()
        .map(|(config, state)| {
            let config_bytes = serde_json::to_vec(config).expect("the config serializes");
            let state_bytes = serde_json::to_vec(state).expect("the state serializes");
            (
                hex(&content_digest::sha256_of(&config_bytes)),
                hex(&content_digest::sha256_of(&state_bytes)),
            )
        })
        .collect();
    let expected: Vec<_> = BYTES_BEFORE_AGITATION
        .iter()
        .map(|(config, state)| ((*config).to_owned(), (*state).to_owned()))
        .collect();
    assert_eq!(digests, expected);
}

/// The hours one act of agitation costs in the fixture.
pub(crate) const AGITATION_HOURS: u64 = 6;

/// The hexes two steps from `origin`: each a neighbour of a neighbour that does not touch `origin`.
fn second_ring(origin: H3CellId) -> Vec<H3CellId> {
    origin
        .immediate_neighbours()
        .iter()
        .flat_map(|near| near.immediate_neighbours().as_slice().to_vec())
        .filter(|far| *far != origin && !origin.is_immediate_neighbour(*far))
        .collect()
}

/// A hex two steps from the workplace: no act may happen there.
fn between() -> H3CellId {
    second_ring(cell(HEXAGON))[0]
}

/// The neighbourhood's hex, three steps from the workplace: no hex is in both rings.
pub(crate) fn neighbourhood() -> H3CellId {
    let workplace = cell(HEXAGON);
    let near_workplace = second_ring(workplace);
    second_ring(between())
        .into_iter()
        .find(|far| {
            *far != workplace
                && !workplace.is_immediate_neighbour(*far)
                && !near_workplace.contains(far)
        })
        .expect("a hexagon has a third ring")
}

pub(crate) fn terms() -> OrganizerAgitationTerms {
    OrganizerAgitationTerms {
        workplace_cell: HEXAGON,
        neighbourhood_cell: neighbourhood().as_u64(),
        agitation_hours: AGITATION_HOURS,
    }
}

/// The class the fixture's collection mandate names, which its agitation addresses.
pub(crate) fn class(config: &OrganizerConfig) -> [u8; 32] {
    config
        .collection
        .as_ref()
        .expect("the fixture collects")
        .social_class_target
}

/// The household-bound campaign with a collection mandate and agitation terms.
pub(crate) fn agitating() -> OrganizerConfig {
    let mut config = aid::captured_collection();
    config.agitation = Some(terms());
    babylon_practice_contract::validate_organizer_config(&config)
        .expect("the agitation terms are valid");
    config
}

pub(crate) fn at_period(config: &OrganizerConfig, period: u64) -> OrganizerState {
    let mut state =
        babylon_practice_contract::initial_organizer_state(config).expect("the campaign opens");
    state.period = period;
    state
}

fn agitate(site: u64) -> OrganizerChoice {
    OrganizerChoice::Agitate { site }
}

pub(crate) fn refusal(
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

/// Resolve the next period with `choice` accepted, or with the standing routine when there is none.
/// The organizer's household has `available` hours.
pub(crate) fn resolve(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: Option<OrganizerChoice>,
    available: u64,
) -> ResolvedOrganizerPeriod {
    let commitment = choice.map(|choice| {
        babylon_practice_contract::admit_organizer(
            config,
            state,
            &support::command(config, state, choice),
        )
        .expect("the choice is admitted")
    });
    let mut time = aid::time(config, 201, available);
    time.period = state.period + 1;
    babylon_practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(state.period + 1, 160),
        commitment.as_ref(),
        &time,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the period resolves")
}

fn book(state: &OrganizerState) -> &AgitationBook {
    state.agitation.as_ref().expect("the campaign keeps a book")
}

#[test]
fn a_campaign_with_terms_opens_an_empty_book_and_both_read_back() {
    let config = agitating();
    let opening =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(opening.agitation, Some(AgitationBook::default()));
    let config_bytes =
        babylon_practice_contract::encode_organizer_config(&config).expect("the config's bytes");
    assert_eq!(
        babylon_practice_contract::decode_organizer_config(&config_bytes),
        Ok(config.clone())
    );
    let resolved = resolve(&config, &at_period(&config, 3), Some(agitate(HEXAGON)), 16);
    assert_eq!(book(&resolved.state).rows().len(), 7);
    let state_bytes = babylon_practice_contract::encode_organizer_state(&resolved.state)
        .expect("the state's bytes");
    assert_eq!(
        babylon_practice_contract::decode_organizer_state(&state_bytes),
        Ok(resolved.state)
    );
    for bytes in [&config_bytes, &state_bytes] {
        assert!(bytes.windows(9).any(|window| window == b"agitation"));
    }
}

#[test]
fn a_campaign_without_terms_keeps_no_book_and_cannot_agitate() {
    let config = aid::captured_collection();
    let state = at_period(&config, 3);
    assert_eq!(state.agitation, None);
    assert_eq!(
        refusal(&config, &state, agitate(HEXAGON)),
        Some(OrganizerRefusal::AgitationUnavailable)
    );
    let config_bytes =
        babylon_practice_contract::encode_organizer_config(&config).expect("the config's bytes");
    let state_bytes =
        babylon_practice_contract::encode_organizer_state(&state).expect("the state's bytes");
    for bytes in [&config_bytes, &state_bytes] {
        assert!(
            !bytes.windows(9).any(|window| window == b"agitation"),
            "no field of agitation is written where there is none"
        );
    }
}

#[test]
fn the_book_exists_exactly_where_the_config_has_terms_and_holds_only_its_class() {
    let config = agitating();
    let state = at_period(&config, 3);
    babylon_practice_contract::validate_organizer_pair(&config, &state).expect("it holds");
    let without = aid::captured_collection();
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&without, &state),
        Err(OrganizerError::InvalidState)
    );
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&config, &at_period(&without, 3)),
        Err(OrganizerError::InvalidState)
    );
    let mut foreign = state.clone();
    foreign.agitation = Some(agitated(HEXAGON, 1));
    assert_ne!(TARGET, class(&config));
    assert_eq!(
        babylon_practice_contract::validate_organizer_pair(&config, &foreign),
        Err(OrganizerError::InvalidState)
    );
    let mut early = state;
    early.period = 0;
    let mut raised = AgitationBook::default();
    raised.agitate(cell(HEXAGON), class(&config));
    early.agitation = Some(raised);
    assert_eq!(
        babylon_practice_contract::validate_organizer_state(&early),
        Err(OrganizerError::InvalidState),
        "nothing is raised before the first period"
    );
}

#[test]
fn the_terms_need_two_hexes_of_the_games_resolution_hours_and_a_class_to_address() {
    let coarser = cell(HEXAGON)
        .immediate_parent()
        .expect("a resolution-7 cell has a parent")
        .as_u64();
    let cases: [fn(&mut OrganizerConfig, u64); 6] = [
        |config, _| config.agitation.as_mut().expect("terms").workplace_cell = 1,
        |config, _| config.agitation.as_mut().expect("terms").neighbourhood_cell = 1,
        |config, coarser| config.agitation.as_mut().expect("terms").workplace_cell = coarser,
        |config, coarser| config.agitation.as_mut().expect("terms").neighbourhood_cell = coarser,
        |config, _| config.agitation.as_mut().expect("terms").agitation_hours = 0,
        |config, _| config.collection = None,
    ];
    for change in cases {
        let mut config = agitating();
        change(&mut config, coarser);
        assert_eq!(
            babylon_practice_contract::validate_organizer_config(&config),
            Err(OrganizerError::InvalidConfig)
        );
    }
    let mut same = agitating();
    same.agitation.as_mut().expect("terms").neighbourhood_cell = HEXAGON;
    babylon_practice_contract::validate_organizer_config(&same)
        .expect("an organization may live where it works");
}

#[test]
fn the_legal_sites_are_the_two_designed_hexes_and_their_immediate_neighbours() {
    let config = agitating();
    let state = at_period(&config, 3);
    let mut legal = 0;
    for designed in [cell(HEXAGON), neighbourhood()] {
        assert_eq!(refusal(&config, &state, agitate(designed.as_u64())), None);
        for near in designed.immediate_neighbours().iter() {
            assert_eq!(refusal(&config, &state, agitate(near.as_u64())), None);
            legal += 1;
        }
        legal += 1;
    }
    assert_eq!(legal, 14);
    assert!(!terms().is_legal_site(between().as_u64()));
    for illegal in [between().as_u64(), PENTAGON, 0, 1, u64::MAX] {
        assert_eq!(
            refusal(&config, &state, agitate(illegal)),
            Some(OrganizerRefusal::InvalidCommand)
        );
    }
}

#[test]
fn agitation_costs_its_hours_and_raises_readiness_at_its_site_and_around_it() {
    let config = agitating();
    let state = at_period(&config, 3);
    let preview = babylon_practice_contract::preview_organizer(
        &config,
        &state,
        &support::command(&config, &state, agitate(HEXAGON)),
    )
    .expect("the act previews");
    assert_eq!(
        (
            preview.refusal,
            preview.required_hours,
            preview.resolves_period
        ),
        (None, AGITATION_HOURS, 4)
    );
    assert!(preview.replaces_standing_work);
    let resolved = resolve(&config, &state, Some(agitate(HEXAGON)), 16);
    let [receipt] = resolved.journal.receipts.as_slice() else {
        panic!("the act replaces the standing routine, so one receipt is written");
    };
    assert_eq!(
        (receipt.choice, receipt.outcome, receipt.hours_spent),
        (
            agitate(HEXAGON),
            OrganizerOutcome::AgitationHeld,
            AGITATION_HOURS
        )
    );
    assert_eq!(
        receipt
            .time_use
            .iter()
            .map(|row| (row.contributor_id, row.actor_id, row.hours))
            .collect::<Vec<_>>(),
        [(201, config.controlled_actor_id, AGITATION_HOURS)],
        "the hours are the organizer's own"
    );
    assert_eq!(
        (receipt.partner_actor_id, receipt.contact_product_id),
        (None, None)
    );
    babylon_practice_contract::validate_organizer_receipt(receipt).expect("the receipt holds");
    let target = class(&config);
    let mut expected = AgitationBook::default();
    expected.agitate(cell(HEXAGON), target);
    assert_eq!(book(&resolved.state), &expected);
    assert_eq!(
        book(&resolved.state).units(cell(HEXAGON), target),
        AGITATION_SITE_UNITS
    );
    assert_eq!(
        book(&resolved.state).units(neighbourhood(), target),
        0,
        "the organization's other hex is not next to the site"
    );
}

#[test]
fn agitation_at_a_neighbour_of_a_designed_hex_is_centred_on_that_neighbour() {
    let config = agitating();
    let near = cell(HEXAGON).immediate_neighbours().as_slice()[0];
    let resolved = resolve(
        &config,
        &at_period(&config, 3),
        Some(agitate(near.as_u64())),
        16,
    );
    let target = class(&config);
    assert_eq!(
        book(&resolved.state).units(near, target),
        AGITATION_SITE_UNITS
    );
    assert_eq!(
        book(&resolved.state).units(cell(HEXAGON), target),
        AGITATION_NEIGHBOUR_UNITS
    );
}

#[test]
fn agitation_without_the_hours_is_insufficient_time_and_raises_nothing() {
    let config = agitating();
    let resolved = resolve(
        &config,
        &at_period(&config, 3),
        Some(agitate(HEXAGON)),
        AGITATION_HOURS - 1,
    );
    assert_eq!(
        (
            resolved.journal.receipts[0].outcome,
            resolved.journal.receipts[0].hours_spent
        ),
        (OrganizerOutcome::InsufficientTime, 0)
    );
    assert_eq!(book(&resolved.state), &AgitationBook::default());
}

#[test]
fn agitation_that_costs_more_than_the_organizers_promised_hours_is_refused() {
    let mut config = agitating();
    config.agitation.as_mut().expect("terms").agitation_hours = 17;
    assert_eq!(
        refusal(&config, &at_period(&config, 3), agitate(HEXAGON)),
        Some(OrganizerRefusal::InsufficientCommittedTime)
    );
}

#[test]
fn readiness_fades_every_resolved_period_before_the_periods_own_act() {
    let config = agitating();
    let target = class(&config);
    let first = resolve(&config, &at_period(&config, 3), Some(agitate(HEXAGON)), 16);
    // A period of the standing routine: the stock fades and nothing renews it.
    let second = resolve(&config, &first.state, None, 16);
    assert_eq!(
        book(&second.state).units(cell(HEXAGON), target),
        AGITATION_SITE_UNITS - 1
    );
    assert_eq!(
        book(&second.state).rows().len(),
        1,
        "each neighbour's one unit is gone"
    );
    // A period that agitates again: the stock fades first, then the act raises it.
    let third = resolve(&config, &second.state, Some(agitate(HEXAGON)), 16);
    assert_eq!(
        book(&third.state).units(cell(HEXAGON), target),
        AGITATION_SITE_UNITS - 2 + AGITATION_SITE_UNITS
    );
    assert_eq!(book(&third.state).rows().len(), 7);
}

#[test]
fn agitation_addresses_the_class_and_carries_no_figure_and_no_hex() {
    let config = agitating();
    let state = at_period(&config, 3);
    let commitment = babylon_practice_contract::admit_organizer(
        &config,
        &state,
        &support::command(&config, &state, agitate(HEXAGON)),
    )
    .expect("the act is admitted");
    let intent = babylon_practice_contract::organizer_practice_intent(&config, &state, &commitment)
        .expect("the act has an intent");
    assert_eq!(intent.practice_id, PracticeId::Agitate);
    assert_eq!(intent.target.tag, PracticeTargetTag::SocialClass);
    assert_eq!(intent.target.identity.as_bytes(), class(&config));
    assert!(
        intent.parameters.is_empty(),
        "the hex is where the act happens, not what it aims at"
    );
    babylon_practice_contract::validate_practice_intent(&intent).expect("the act is agitation");
    let elsewhere = babylon_practice_contract::admit_organizer(
        &config,
        &state,
        &support::command(&config, &state, agitate(neighbourhood().as_u64())),
    )
    .expect("the act is admitted");
    assert_ne!(
        commitment.commitment_id, elsewhere.commitment_id,
        "the order binds the site"
    );
}

#[test]
fn only_an_act_of_agitation_writes_that_agitation_was_held() {
    let config = agitating();
    let resolved = resolve(&config, &at_period(&config, 3), Some(agitate(HEXAGON)), 16);
    let mut receipt = resolved.journal.receipts[0].clone();
    receipt.choice = OrganizerChoice::CallStrike {
        asked_steps: 1,
        workplace: None,
    };
    assert_eq!(
        babylon_practice_contract::validate_organizer_receipt(&receipt),
        Err(OrganizerError::InvalidState)
    );
}

/// Play `choices` from the opening, one a period, and read the organizer's view of what they left.
fn view_after(config: &OrganizerConfig, choices: &[OrganizerChoice]) -> OrganizerView {
    let mut state =
        babylon_practice_contract::initial_organizer_state(config).expect("the campaign opens");
    let mut journal = OrganizerPeriodJournal::empty();
    for choice in choices {
        let resolved = resolve(config, &state, Some(*choice), 16);
        journal
            .append(resolved.journal)
            .expect("the period joins the journal");
        state = resolved.state;
    }
    babylon_practice_contract::organizer_view(config, &state, &journal, config.controlled_actor_id)
        .expect("the organizer reads the campaign")
}

#[test]
fn the_view_shows_the_terms_and_the_readiness_at_the_two_hexes() {
    let config = agitating();
    let there = neighbourhood().as_u64();
    assert_eq!(
        view_after(&config, &[]).agitation,
        Some(OrganizerAgitationNotice {
            workplace_cell: HEXAGON,
            neighbourhood_cell: there,
            agitation_hours: AGITATION_HOURS,
            workplace_readiness: 0,
            workplace_readiness_after_fade: 0,
            neighbourhood_readiness: 0,
        })
    );
    let standing = AGITATION_SITE_UNITS - (AGITATION_SITE_UNITS / AGITATION_FADE_DIVISOR).max(1)
        + AGITATION_SITE_UNITS;
    let notice = view_after(&config, &[agitate(HEXAGON), agitate(HEXAGON)])
        .agitation
        .expect("the campaign has terms");
    assert_eq!(
        (notice.workplace_readiness, notice.neighbourhood_readiness),
        (standing, 0)
    );
    // A call resolves after the next fade, so the view also shows what that fade will leave: the
    // most steps a call put now may ask.
    assert_eq!(
        notice.workplace_readiness_after_fade,
        standing - (standing / AGITATION_FADE_DIVISOR).max(1)
    );
    // The view carries every stock the book holds, for the map: the site and its six neighbours.
    let shown = view_after(&config, &[agitate(HEXAGON), agitate(HEXAGON)]);
    assert_eq!(shown.agitation_readiness.len(), 7);
    assert_eq!(
        shown
            .agitation_readiness
            .iter()
            .filter(|row| row.cell == HEXAGON)
            .map(|row| row.units)
            .collect::<Vec<_>>(),
        vec![standing]
    );
    let none = view_after(&config, &[]);
    assert_eq!(none.agitation_readiness, vec![]);
    assert!(
        !serde_json::to_string(&none)
            .expect("the view serializes")
            .contains("agitation_readiness"),
        "a view with no readiness does not name the list"
    );
    let notice = view_after(&config, &[agitate(HEXAGON), agitate(there)])
        .agitation
        .expect("the campaign has terms");
    assert_eq!(
        (notice.workplace_readiness, notice.neighbourhood_readiness),
        (AGITATION_SITE_UNITS - 1, AGITATION_SITE_UNITS)
    );
}

#[test]
fn a_view_without_terms_shows_no_agitation_and_writes_no_such_field() {
    for config in [support::config(), aid::captured()] {
        let view = view_after(&config, &[]);
        assert_eq!(view.agitation, None);
        let text = serde_json::to_string(&view).expect("the view writes");
        assert!(!text.contains("agitation"), "{text}");
    }
}
