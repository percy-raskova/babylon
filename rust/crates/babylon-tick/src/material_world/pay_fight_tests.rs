//! The pay fight's section of the register (ADR323): the organization's standing call read as the weighings' call,
//! the book and the next period's orders kept with the world and read back the same, and the weighings of a close
//! on the hand-built paid world `agency_control`, whose employer pays the donors a wage.

use std::collections::HashMap;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementResolver;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AboveRollsCause, AboveRollsOrder, CircuitAccounting, Employer, FinalDemandPrincipalId,
    FundPaymentOrder, GaveWay, LaborCapacityRow, MaterialCatalog, MaterialCircuitState, MemberDues,
    MemberLaborCapacityRow, OrderReceipt, OrganizationAccountId, PayFightBook, PeriodOrders,
    RateOrder, SiteId, StaffingMemberId, StrikeCall, StrikeFund, UnitId, WageShareOrder,
    WithheldOrder, WithheldReceipt, MEMBER_DUES_BPS, PAY_FIGHT_BOOK_DOMAIN,
};
use babylon_practice_contract::{
    MemberRole, OrganizationBook, OrganizationContract, OrganizationMember, OrganizationRoster,
    OrganizerAllocation, OrganizerChoice, OrganizerCollectionMandate, OrganizerCommand,
    OrganizerCommitment, OrganizerConfig, OrganizerContribution, OrganizerDuesTerms,
    OrganizerGiftConsent, OrganizerHouseholdBinding, OrganizerMeetingOrder,
    OrganizerOrganizingDemand, OrganizerParticipant, OrganizerPartner, OrganizerPartnerPolicy,
    OrganizerState, OrganizerStrikeCall, OrganizerStrikeTerms, OrganizerTimeBindingMode,
    SlideRecord, StateForces, StrikeLine, CONTRACT_TERM_PERIODS, ORGANIZER_SCHEMA_VERSION,
};
use std::collections::BTreeSet;

use super::pay_fight::{self, PayFightAsks};
use super::tests::agency_control;
use super::{
    MaterialWorldError, MaterialWorldRegister, PayFightOutcomes, PayFightRegister,
    PreparedMaterialWorld,
};
use crate::class_orientation::Movement;

const REGISTER_V7: &[u8] = b"babylon.material-world-register.v7\0";
const REGISTER_PAY_FIGHT: &[u8] = b"babylon.material-world-register.pf\0";

pub(super) fn resolver() -> StableElementResolver {
    StableElementResolver::seal(
        &HypergraphStore::new(),
        "pay-fight/fixture",
        &HashMap::new(),
        &HashMap::new(),
    )
    .expect("an empty resolver seals")
}

/// The donors' own work: the employer's site and its unit of hours, paid a wage of $24.
pub(super) fn terms() -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: agency_control::site(agency_control::EMPLOYER).as_bytes(),
        unit_id: agency_control::unit(90).as_bytes(),
    }
}

fn employer_call(asked_steps: u16) -> StrikeCall {
    StrikeCall {
        site_id: agency_control::site(agency_control::EMPLOYER),
        unit_id: agency_control::unit(90),
        asked_steps,
    }
}

fn organizer(strike: Option<OrganizerStrikeTerms>) -> (OrganizerConfig, OrganizerState) {
    let partner = |actor_id: u64, authority: u8| OrganizerPartner {
        actor_id,
        authority_id: [authority; 16],
        label: format!("Fixture partner {actor_id}"),
        policy: OrganizerPartnerPolicy::Participate,
        permits_work_report: true,
        permits_maintenance_report: false,
    };
    let config = OrganizerConfig {
        prisons: None,
        doctrine: None,
        election: None,
        agitation: None,
        dues: None,
        organization: None,
        strike,
        hearing: None,
        review: None,
        schema_version: ORGANIZER_SCHEMA_VERSION,
        collection: None,
        campaign_id: [3; 16],
        controlled_actor_id: 101,
        input_authority_id: [8; 16],
        organization_label: "Fixture organizing collective".to_owned(),
        workplace_id: 104,
        workplace_process_id: [7; 32],
        workplace_label: "Fixture workplace".to_owned(),
        workplace_partner: partner(102, 9),
        neighborhood_partner: partner(103, 10),
        participants: [(201, 101, 16), (202, 102, 8), (203, 103, 8)]
            .into_iter()
            .map(|(contributor_id, actor_id, hours)| OrganizerParticipant {
                contributor_id,
                label: format!("Participant {contributor_id}"),
                available_hours: hours,
                commitments: vec![OrganizerContribution { actor_id, hours }],
                concern: "Fixture concern".to_owned(),
                objection: "Fixture objection".to_owned(),
                review_condition: "Fixture review".to_owned(),
            })
            .collect(),
        time_binding: OrganizerTimeBindingMode::FixedTimeControl,
        aid_bindings: vec![],
        county_workplaces: Vec::new(),
        county_landlords: Vec::new(),
        faction: None,
        county_lender: None,
        county_doors: None,
        inquiry_hours: 12,
        contact_hours: 8,
        partner_response_hours: 2,
        initial_agreement_through_period: 3,
        contact_renewal_periods: 2,
        content_digest: [5; 32],
        initial_observations: vec![],
    };
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the organizer opens");
    state.period = 4;
    (config, state)
}

fn opening() -> (MaterialCatalog, MaterialWorldRegister) {
    let (catalog, state) = agency_control::opening_with_cash(0, 10_000_000_000);
    let register =
        MaterialWorldRegister::try_new(&catalog, 0, state).expect("the paid world opens");
    (catalog, register)
}

#[test]
fn the_organizations_standing_call_is_the_weighings_call_at_its_own_workplace() {
    let (config, mut state) = organizer(Some(terms()));
    assert!(
        pay_fight::strike_calls(&config, &state).is_empty(),
        "no call stands"
    );
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: 4,
        workplace: None,
        line: None,
    });
    assert_eq!(
        pay_fight::strike_calls(&config, &state),
        vec![employer_call(2)],
        "the call is put at the site and unit captured for the organization's members"
    );
}

/// The organizer with its own money account and each participant's hours bound to a household: participant 201
/// gives its hours to the organization itself, 202 and 203 to its partners.
pub(super) fn funded_organizer() -> (OrganizerConfig, OrganizerState) {
    let (mut config, state) = organizer(Some(terms()));
    config.time_binding = OrganizerTimeBindingMode::Household {
        bindings: [(201, 21), (202, 22), (203, 23)]
            .into_iter()
            .map(|(contributor_id, household)| OrganizerHouseholdBinding {
                contributor_id,
                principal_id: [household; 32],
            })
            .collect(),
    };
    config.collection = Some(OrganizerCollectionMandate {
        mandate_id: [8; 32],
        source_hash: [9; 32],
        actor_id: config.controlled_actor_id,
        contributor_id: 201,
        household_principal_id: [21; 32],
        organization_account_id: [96; 32],
        social_class_target: [97; 32],
        labor_unit_id: agency_control::unit(90).as_bytes(),
        cash_consent: OrganizerGiftConsent::Accept,
        initial_cash_micros: 400_000,
        maximum_cash_micros: 400_000,
        protected_cash_floor_micros: 0,
        collection_hours: 2,
    });
    (config, state)
}

#[test]
fn the_organizations_own_account_is_the_fund_of_its_standing_call_and_pays_its_own_households() {
    let (config, mut state) = funded_organizer();
    assert!(
        pay_fight::strike_funds(&config, &state).is_empty(),
        "no call stands, so no fund pays"
    );
    assert_eq!(
        pay_fight::strike_members(&config),
        BTreeSet::from([FinalDemandPrincipalId::from_bytes([21; 32])]),
        "its members are its own households, whether or not a call stands"
    );
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: 4,
        workplace: None,
        line: None,
    });
    assert_eq!(
        pay_fight::strike_funds(&config, &state),
        vec![StrikeFund {
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            organization: OrganizationAccountId::from_bytes([96; 32]),
            members: BTreeSet::from([FinalDemandPrincipalId::from_bytes([21; 32])]),
        }],
        "the fund is the account its collections fill; its members are the households whose people give \
         their hours to the organization itself"
    );
    let (unbound, mut state) = organizer(Some(terms()));
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: 4,
        workplace: None,
        line: None,
    });
    assert!(
        pay_fight::strike_funds(&unbound, &state).is_empty(),
        "an organization with no account of its own, or no household of its own, pays nobody"
    );
}

/// A call at another workplace where the organization has members (ADR349 R2, R4) is the weighings' call there,
/// and the fund behind it is the same account paying the same members: the weighings pay strike pay only to those
/// of them paid a wage where the call stands, each payment a transfer out of that account (PF3).
#[test]
fn a_call_elsewhere_is_the_weighings_call_there_and_its_fund_is_the_organizations_account() {
    let (config, mut state) = funded_organizer();
    let elsewhere = OrganizerStrikeTerms {
        site_id: agency_control::site(agency_control::RETAILER).as_bytes(),
        unit_id: agency_control::unit(90).as_bytes(),
    };
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 3,
        called_period: 4,
        workplace: Some(elsewhere),
        line: None,
    });
    assert_eq!(
        pay_fight::strike_calls(&config, &state),
        vec![StrikeCall {
            site_id: agency_control::site(agency_control::RETAILER),
            unit_id: agency_control::unit(90),
            asked_steps: 3,
        }],
        "the call stands where it names, not at the organization's own workplace"
    );
    assert_eq!(
        pay_fight::strike_funds(&config, &state),
        vec![StrikeFund {
            site_id: agency_control::site(agency_control::RETAILER),
            unit_id: agency_control::unit(90),
            organization: OrganizationAccountId::from_bytes([96; 32]),
            members: BTreeSet::from([FinalDemandPrincipalId::from_bytes([21; 32])]),
        }],
        "the fund behind it is the organization's own account"
    );
    let won = GaveWay {
        period: 5,
        employer: Employer::Owners(agency_control::site(agency_control::EMPLOYER)),
        site_id: agency_control::site(agency_control::EMPLOYER),
        unit_id: agency_control::unit(90),
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    assert_eq!(
        pay_fight::end_won_calls(
            &config,
            &mut state,
            &[],
            &PayFightBook::default(),
            5,
            &[won]
        ),
        Ok(vec![]),
        "a win at the organization's own workplace does not end a call that stands elsewhere"
    );
    assert!(state.strike_call.is_some());
}

/// The funded organizer whose own workplace is the retailer, where nobody is paid a wage, with a book whose roster
/// holds the organizer and, whole, the donors' household group, paid a wage of $24 at the employer.
fn whole_member_elsewhere() -> (OrganizerConfig, OrganizerState) {
    let (mut config, mut state) = funded_organizer();
    config.strike = Some(OrganizerStrikeTerms {
        site_id: agency_control::site(agency_control::RETAILER).as_bytes(),
        unit_id: agency_control::unit(90).as_bytes(),
    });
    config.dues = Some(OrganizerDuesTerms {
        share_bps: MEMBER_DUES_BPS,
    });
    let organizer = OrganizationMember::new(1, [21; 32], 0, MemberRole::Organizer, 4);
    let donors = OrganizationMember::new(
        1,
        agency_control::donor().as_bytes(),
        2,
        MemberRole::Supporter,
        4,
    );
    state.organization = Some(OrganizationBook {
        roster: OrganizationRoster::new(
            1,
            8,
            [organizer, donors]
                .into_iter()
                .map(|member| (member.id, member))
                .collect(),
        )
        .expect("the roster"),
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations: vec![],
        detentions: vec![],
        cold: vec![],
        brought: vec![],
        contracts: vec![],
        whole_member_workplaces: vec![],
        investigated_workplaces: vec![],
        organizing_demands: vec![],
    });
    (config, state)
}

/// ADR349 R10: a household group on the roster whole is a member wherever it is paid a wage as the period opens.
/// The close reads where from the economy, never the organization's own workplace, and the organization may call
/// there.
#[test]
fn a_whole_member_group_is_placed_where_it_is_paid_besides_the_organizations_own_workplace() {
    let (_, world) = agency_control::opening_with_cash(20_000_000_000, 0);
    let (config, mut state) = whole_member_elsewhere();
    let own = config.strike.expect("the campaign offers a call");
    assert_eq!(
        pay_fight::whole_member_workplaces(&config, &state, &world),
        Ok(vec![terms()]),
        "the donors are paid a wage at the employer, so the organization has members there"
    );
    let (mut at_home, _) = whole_member_elsewhere();
    at_home.strike = Some(terms());
    assert_eq!(
        pay_fight::whole_member_workplaces(&at_home, &state, &world),
        Ok(Vec::new()),
        "the organization's own workplace is never kept among the others"
    );
    let (unbound, _) = organizer(Some(own));
    assert_eq!(
        pay_fight::whole_member_workplaces(&unbound, &organizer(Some(own)).1, &world),
        Ok(Vec::new()),
        "a campaign that keeps no book has no whole members to place"
    );
    state
        .organization
        .as_mut()
        .expect("the book")
        .whole_member_workplaces = vec![terms()];
    assert_eq!(
        babylon_practice_contract::strike_workplaces(&config, &state),
        vec![own, terms()]
    );
}

/// The whole member organizer with a call of eight steps standing where the donors' group is paid a wage.
fn whole_member_call() -> (OrganizerConfig, OrganizerState) {
    let (config, mut state) = whole_member_elsewhere();
    state
        .organization
        .as_mut()
        .expect("the book")
        .whole_member_workplaces = vec![terms()];
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 8,
        called_period: 0,
        workplace: Some(terms()),
        line: None,
    });
    (config, state)
}

/// The paid world's first close, weighing `asks`: the closed world, with the next period's orders in its section.
fn weighed(asks: &PayFightAsks) -> (MaterialCatalog, PreparedMaterialWorld, PayFightOutcomes) {
    let (catalog, world) = agency_control::opening_with_cash(20_000_000_000, 0);
    let register = MaterialWorldRegister::try_new(&catalog, 0, world)
        .expect("the paid world opens")
        .with_pay_fight(&catalog, PayFightRegister::opening(), None)
        .expect("the opening section fits");
    let mut prepared = register.prepare_next(&catalog).expect("the close");
    let outcomes = prepared
        .weigh_pay_fight(&catalog, asks, &[], &[], &resolver())
        .expect("the weighings of the close");
    (catalog, prepared, outcomes)
}

/// The donors' pay given up at eight steps, which the fund holds: 640 hours at $24.
fn donors_strike_pay() -> Currency {
    agency_control::money(640 * 24_000_000)
}

/// ADR349 R10: a call where a whole member group is paid is the weighings' call there, its fund pays the roster's
/// members, and only those paid there stop and are paid strike pay, out of the organization's account to the
/// micro-unit; the dues stay the roster's.
#[test]
fn a_call_where_a_whole_member_group_is_paid_pays_it_by_the_roster() {
    let (config, state) = whole_member_call();
    let members = BTreeSet::from([
        agency_control::donor(),
        FinalDemandPrincipalId::from_bytes([21; 32]),
    ]);
    let asks = PayFightAsks::of(&config, &state);
    assert_eq!(asks.calls, vec![employer_call(8)]);
    assert_eq!(
        asks.funds,
        vec![StrikeFund {
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            organization: OrganizationAccountId::from_bytes([96; 32]),
            members: members.clone(),
        }],
        "the fund behind the call pays the roster's members"
    );
    assert_eq!(
        asks.dues,
        vec![MemberDues {
            organization: OrganizationAccountId::from_bytes([96; 32]),
            members,
            share_bps: MEMBER_DUES_BPS,
        }],
        "the roster's members pay dues, as before"
    );
    let (_, prepared, outcomes) = weighed(&asks);
    let orders = prepared
        .register()
        .pay_fight()
        .and_then(PayFightRegister::orders)
        .expect("the weighings order the next period");
    let paid: Vec<_> = orders
        .fund_payments
        .iter()
        .map(|row| (row.organization, row.household, row.amount))
        .collect();
    assert_eq!(
        paid,
        vec![(
            OrganizationAccountId::from_bytes([96; 32]),
            agency_control::donor(),
            donors_strike_pay()
        )],
        "strike pay goes from the organization's account to the members paid where the call stands, alone, the \
         donors' pay given up"
    );
    assert!(outcomes
        .decisions
        .iter()
        .all(|decision| decision.household == agency_control::donor()));
    assert_eq!(
        orders
            .wage_shares
            .iter()
            .map(|row| row.payer)
            .collect::<Vec<_>>(),
        vec![agency_control::donor()],
        "the members paid a wage in the period pay their dues"
    );
}

/// ADR349 R10: the period the orders of a call where a whole member group is paid are given in pays the strike pay
/// out of the organization's account to the group and takes the dues from its pay, and makes and loses no money.
#[test]
fn the_strike_pay_of_a_call_where_a_whole_member_group_is_paid_moves_money_exactly() {
    let (config, state) = whole_member_call();
    let (catalog, prepared, _) = weighed(&PayFightAsks::of(&config, &state));
    let orders = prepared
        .register()
        .pay_fight()
        .and_then(PayFightRegister::orders)
        .expect("the weighings order the next period");
    let opening = prepared.register().state();
    let closed = babylon_material_circuit::close_material_period_with_orders(
        &catalog, opening, None, orders,
    )
    .expect("the period of the orders closes");
    // The fixture's hours, the same in the period after.
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        panic!("the paid world keeps money");
    };
    let next_labor = opening
        .labor
        .iter()
        .filter(|row| row.period == opening.period)
        .map(|row| LaborCapacityRow {
            period: closed.next_period(),
            ..*row
        })
        .collect();
    let member_labor = economy
        .member_labor
        .iter()
        .filter(|row| row.period == opening.period)
        .map(|row| MemberLaborCapacityRow {
            period: closed.next_period(),
            ..*row
        })
        .collect();
    let next = closed
        .finish_with_workforce(&catalog, next_labor, member_labor)
        .expect("the period finishes");
    let total = |state: &MaterialCircuitState| match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals"),
        CircuitAccounting::PhysicalControl => panic!("the paid world keeps money"),
    };
    assert_eq!(total(&next.state), total(opening), "money is conserved");
    let strike_pay: Vec<_> = next
        .orders
        .iter()
        .filter_map(|receipt| match receipt {
            OrderReceipt::FundPayment(payment) => Some((
                payment.order.organization,
                payment.order.household,
                payment.order.amount,
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        strike_pay,
        vec![(
            OrganizationAccountId::from_bytes([96; 32]),
            agency_control::donor(),
            donors_strike_pay()
        )],
        "the strike pay is paid to the micro-unit"
    );
    let dues: i128 = next
        .orders
        .iter()
        .filter_map(|receipt| match receipt {
            OrderReceipt::WageShare(share) => Some(share.amount.micro_units()),
            _ => None,
        })
        .sum();
    assert_eq!(
        agency_control::cash(&next.state, agency_control::organization()),
        agency_control::cash(opening, agency_control::organization())
            - donors_strike_pay().micro_units()
            + dues,
        "the organization's account pays the strike pay and takes the dues, and nothing else"
    );
}

#[test]
fn the_organizations_member_households_pay_dues_where_the_campaign_takes_them() {
    let (mut config, mut state) = funded_organizer();
    assert!(
        pay_fight::strike_dues(&config, &state).is_empty(),
        "a campaign that writes no dues takes none"
    );
    config.dues = Some(OrganizerDuesTerms {
        share_bps: MEMBER_DUES_BPS,
    });
    let dues = vec![MemberDues {
        organization: OrganizationAccountId::from_bytes([96; 32]),
        members: BTreeSet::from([FinalDemandPrincipalId::from_bytes([21; 32])]),
        share_bps: 200,
    }];
    assert_eq!(
        pay_fight::strike_dues(&config, &state),
        dues,
        "its own households pay the account its collections fill, with no call standing"
    );
    assert_eq!(
        PayFightAsks::of(&config, &state),
        PayFightAsks {
            dues: dues.clone(),
            ..PayFightAsks::default()
        }
    );
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 2,
        called_period: 4,
        workplace: None,
        line: None,
    });
    let asks = PayFightAsks::of(&config, &state);
    assert_eq!(
        (asks.calls.len(), asks.funds.len(), asks.dues),
        (1, 1, dues),
        "and with one"
    );
    let (mut unbound, _) = organizer(Some(terms()));
    unbound.dues = config.dues;
    assert!(
        pay_fight::strike_dues(&unbound, &state).is_empty(),
        "an organization with no account of its own, or no household of its own, takes none"
    );
}

#[test]
fn a_won_call_ends_and_any_other_win_leaves_it_standing() {
    let (config, mut state) = organizer(Some(terms()));
    let call = Some(OrganizerStrikeCall {
        asked_steps: 1,
        called_period: 4,
        workplace: None,
        line: None,
    });
    state.strike_call = call;
    let win = |site_id, unit_id| GaveWay {
        period: 5,
        employer: Employer::Owners(site_id),
        site_id,
        unit_id,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    let elsewhere = win(
        agency_control::site(agency_control::RETAILER),
        agency_control::unit(90),
    );
    let book = PayFightBook::default();
    assert_eq!(
        pay_fight::end_won_calls(&config, &mut state, &[], &book, 5, &[elsewhere]),
        Ok(vec![])
    );
    assert_eq!(state.strike_call, call);
    let here = win(
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    assert_eq!(
        pay_fight::end_won_calls(&config, &mut state, &[], &book, 5, &[elsewhere, here]),
        Ok(vec![employer_call(1)]),
        "the call it ended is the one its employer gave way to"
    );
    assert_eq!(state.strike_call, None, "a won call is not put again");
}

/// A strike that stands at two workplaces (ADR506) puts a call and its fund at each, in workplace order, and goes on at
/// the one whose employer held out. Each win leaves its own contract.
#[test]
fn a_strike_at_two_workplaces_is_weighed_at_both_and_goes_on_where_the_employer_holds_out() {
    let (config, mut state) = organizer(Some(terms()));
    let (here, there) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::site(agency_control::RETAILER),
    );
    let unit = agency_control::unit(90);
    let call = |called_period, workplace| OrganizerStrikeCall {
        asked_steps: 1,
        called_period,
        workplace,
        line: None,
    };
    let elsewhere = OrganizerStrikeTerms {
        site_id: there.as_bytes(),
        unit_id: unit.as_bytes(),
    };
    state.put_call(call(3, None));
    state.put_call(call(4, Some(elsewhere)));
    state.organization = Some(organization_book());
    let calls = pay_fight::strike_calls(&config, &state);
    let places: Vec<_> = calls.iter().map(|row| (row.site_id, row.unit_id)).collect();
    assert_eq!(
        BTreeSet::from_iter(places.clone()),
        BTreeSet::from([(here, unit), (there, unit)])
    );
    assert!(places.is_sorted(), "in the order the weighings take them");
    let win = |site_id| GaveWay {
        period: 5,
        employer: Employer::Owners(site_id),
        site_id,
        unit_id: unit,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    let book = book_with_one_ask(here, unit);
    let ended =
        pay_fight::end_won_calls(&config, &mut state, &[], &book, 5, &[win(here)]).expect("won");
    assert_eq!(ended, vec![employer_call(1)]);
    assert_eq!(
        state.standing_calls().collect::<Vec<_>>(),
        vec![call(4, Some(elsewhere))],
        "the strike goes on at the other workplace"
    );
    assert_eq!(
        state.standing_strike_began(),
        Some(3),
        "and is the same strike"
    );
    let contracts = |state: &OrganizerState| {
        let book = state.organization.as_ref().expect("the book");
        book.contracts
            .iter()
            .map(|row| row.site_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(contracts(&state), vec![here.as_bytes()]);
    let book = book_with_one_ask(there, unit);
    let ended =
        pay_fight::end_won_calls(&config, &mut state, &[], &book, 6, &[win(there)]).expect("won");
    assert_eq!(ended.len(), 1);
    assert_eq!(state.standing_calls().count(), 0);
    assert_eq!(state.standing_strike_began(), None);
    assert_eq!(contracts(&state).len(), 2);
}

/// An organization book whose roster holds its organizer alone, with no contract.
fn organization_book() -> OrganizationBook {
    let organizer = OrganizationMember::new(1, [9; 32], 0, MemberRole::Organizer, 4);
    OrganizationBook {
        roster: OrganizationRoster::new(1, 8, [(organizer.id, organizer)].into_iter().collect())
            .expect("the organizer's roster"),
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations: vec![],
        detentions: vec![],
        cold: vec![],
        brought: vec![],
        contracts: vec![],
        whole_member_workplaces: vec![],
        investigated_workplaces: vec![],
        organizing_demands: vec![],
    }
}

/// A book whose one ask stands at `site` and `unit`: put at a rate of 24, asking 26, since period 4.
fn book_with_one_ask(site: SiteId, unit: UnitId) -> PayFightBook {
    let mut bytes = PAY_FIGHT_BOOK_DOMAIN.to_vec();
    bytes.extend_from_slice(&0_u64.to_be_bytes());
    bytes.extend_from_slice(&1_u64.to_be_bytes());
    bytes.extend_from_slice(&site.as_bytes());
    bytes.extend_from_slice(&unit.as_bytes());
    bytes.extend_from_slice(&24_i128.to_be_bytes());
    bytes.extend_from_slice(&26_i128.to_be_bytes());
    bytes.extend_from_slice(&640_u64.to_be_bytes());
    bytes.extend_from_slice(&4_u64.to_be_bytes());
    // No workplace's hours kept, and no household's count.
    bytes.extend_from_slice(&0_u64.to_be_bytes());
    bytes.extend_from_slice(&0_u64.to_be_bytes());
    PayFightBook::from_canonical_bytes(&bytes).expect("a book with one ask")
}

#[test]
fn a_won_call_leaves_the_organization_the_rise_it_won() {
    let (config, mut state) = organizer(Some(terms()));
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 1,
        called_period: 4,
        workplace: None,
        line: None,
    });
    state.organization = Some(organization_book());
    let (site, unit) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let book = book_with_one_ask(site, unit);
    let won = GaveWay {
        period: 5,
        employer: Employer::Owners(site),
        site_id: site,
        unit_id: unit,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    assert_eq!(
        pay_fight::end_won_calls(&config, &mut state, &[], &book, 5, &[won]),
        Ok(vec![employer_call(1)])
    );
    assert_eq!(
        state.organization.expect("the book").contracts,
        vec![OrganizationContract {
            site_id: site.as_bytes(),
            unit_id: unit.as_bytes(),
            from_period: 6,
            last_period: 63,
            rise_micros_per_hour: 1,
            line: None,
        }],
        "the contract holds from the period after the close for a term of 58 periods, the rise on the rate the \
         call was first put on"
    );
}

/// A call withdrawn in the period its employer gives way at the close is won (ADR323, the order inside a period:
/// the employer's answer at the close of N reads the stoppage of N, under the call that stood through N, and the
/// withdrawal is a decision for N+1; ADR349 R2: a call stands until withdrawn or won). The win ends the call that
/// stood as the period opened and leaves the organization the rise it won.
#[test]
fn a_call_withdrawn_in_the_period_its_employer_gives_way_ends_won() {
    let (config, mut state) = organizer(Some(terms()));
    let stood = OrganizerStrikeCall {
        asked_steps: 1,
        called_period: 4,
        workplace: None,
        line: None,
    };
    // The organization withdrew the call during the period: its record holds no call at the close.
    state.strike_call = None;
    state.organization = Some(organization_book());
    let (site, unit) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let book = book_with_one_ask(site, unit);
    let won = GaveWay {
        period: 5,
        employer: Employer::Owners(site),
        site_id: site,
        unit_id: unit,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    assert_eq!(
        pay_fight::end_won_calls(&config, &mut state, &[stood], &book, 5, &[won]),
        Ok(vec![employer_call(1)]),
        "the call that stood through the struck period is the one its employer gave way to"
    );
    assert_eq!(state.strike_call, None);
    assert_eq!(
        state.organization.expect("the book").contracts,
        vec![OrganizationContract {
            site_id: site.as_bytes(),
            unit_id: unit.as_bytes(),
            from_period: 6,
            last_period: 63,
            rise_micros_per_hour: 1,
            line: None,
        }],
        "the withdrawn call's win is kept as a contract"
    );
}

/// The Director's ruling of 2026-12-17 on trade-union strikes: the contract a call wins keeps the line the call
/// was put under, whether the call still stands at the close or only stood through the period, and renewal keeps
/// it. A call put under no line leaves a contract with none.
#[test]
fn a_won_contract_keeps_the_line_its_call_was_put_under() {
    let (site, unit) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let won = GaveWay {
        period: 5,
        employer: Employer::Owners(site),
        site_id: site,
        unit_id: unit,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    for line in [
        Some(StrikeLine::TradeUnion),
        Some(StrikeLine::AntiImperialist),
        None,
    ] {
        let call = OrganizerStrikeCall {
            asked_steps: 1,
            called_period: 4,
            workplace: None,
            line,
        };
        for standing in [true, false] {
            let (config, mut state) = organizer(Some(terms()));
            state.strike_call = standing.then_some(call);
            state.organization = Some(organization_book());
            let stood = (!standing).then_some(call);
            pay_fight::end_won_calls(
                &config,
                &mut state,
                stood.as_slice(),
                &book_with_one_ask(site, unit),
                5,
                &[won],
            )
            .expect("the call is won");
            let contract = state.organization.expect("the book").contracts[0];
            assert_eq!(contract.line, line, "standing {standing}");
            assert_eq!(
                contract.renewed().expect("a term more").line,
                line,
                "renewal keeps the line"
            );
        }
    }
}

/// Q8 (b) of the Director's ruling of 2026-12-17 on trade-union strikes: members' struck hours in a period under an
/// anti-imperialist call count in O as hours given to the organization; under a trade-union call, or a call under
/// no line, they do not, and hours a household off the roster withheld never do.
#[test]
fn members_struck_hours_under_an_anti_imperialist_call_count_as_hours_given_to_the_organization() {
    let member = FinalDemandPrincipalId::from_bytes([9; 32]);
    let outsider = FinalDemandPrincipalId::from_bytes([10; 32]);
    let withheld = |payee: FinalDemandPrincipalId, hours| WithheldReceipt {
        period: 5,
        member_id: StaffingMemberId::from_bytes(payee.as_bytes()),
        site_id: agency_control::site(agency_control::EMPLOYER),
        payee,
        rolls_hours: 40,
        withheld_hours: hours,
    };
    let rows = [withheld(member, 30), withheld(outsider, 40)];
    let organization = |line| {
        let (_, mut state) = organizer(Some(terms()));
        state.organization = Some(organization_book());
        state.strike_call = Some(OrganizerStrikeCall {
            asked_steps: 1,
            called_period: 4,
            workplace: None,
            line,
        });
        let movement = Movement::read(&state, None, None, &StateForces::default(), &rows)
            .expect("an organization");
        let there = movement
            .workplaces
            .get(&agency_control::site(agency_control::EMPLOYER))
            .copied()
            .unwrap_or_default();
        assert_eq!(
            (there.given, there.against),
            (movement.organization_hours, 0),
            "the hours were all struck at the one workplace"
        );
        movement.organization_hours
    };
    assert_eq!(organization(Some(StrikeLine::AntiImperialist)), 30);
    assert_eq!(organization(Some(StrikeLine::TradeUnion)), 0);
    assert_eq!(organization(None), 0);
}

/// The struck hours of a strike at two workplaces count each by the line of the call at its own (ADR506).
#[test]
fn struck_hours_count_by_the_line_of_the_call_where_they_were_struck() {
    let member = FinalDemandPrincipalId::from_bytes([9; 32]);
    let (here, there) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::site(agency_control::RETAILER),
    );
    let withheld = |site_id, withheld_hours| WithheldReceipt {
        period: 5,
        member_id: StaffingMemberId::from_bytes([9; 32]),
        site_id,
        payee: member,
        rolls_hours: 40,
        withheld_hours,
    };
    let rows = [withheld(here, 30), withheld(there, 7)];
    let hours = |own: StrikeLine, other: StrikeLine| {
        let (_, mut state) = organizer(Some(terms()));
        state.organization = Some(organization_book());
        let call = |called_period, workplace, line| OrganizerStrikeCall {
            asked_steps: 1,
            called_period,
            workplace,
            line: Some(line),
        };
        state.put_call(call(3, None, own));
        let elsewhere = OrganizerStrikeTerms {
            site_id: there.as_bytes(),
            unit_id: agency_control::unit(90).as_bytes(),
        };
        state.put_call(call(4, Some(elsewhere), other));
        Movement::read(&state, None, None, &StateForces::default(), &rows)
            .expect("an organization")
            .organization_hours
    };
    let (union, line) = (StrikeLine::TradeUnion, StrikeLine::AntiImperialist);
    assert_eq!(hours(line, line), 37);
    assert_eq!(hours(union, line), 7);
    assert_eq!(hours(line, union), 30);
    assert_eq!(hours(union, union), 0);
}

/// The organization's state with a contract won at the close of `won_at` at its own workplace: the measured play's
/// shape, a contract won at the close of 46.
fn contracted_at_close(won_at: u64) -> (OrganizerConfig, OrganizerState, OrganizationContract) {
    let (config, mut state) = organizer(Some(terms()));
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 1,
        called_period: won_at - 1,
        workplace: None,
        line: None,
    });
    state.organization = Some(organization_book());
    let (site, unit) = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let won = GaveWay {
        period: won_at,
        employer: Employer::Owners(site),
        site_id: site,
        unit_id: unit,
        count: agency_control::money(2),
        year_of_ask: agency_control::money(1),
        rate: agency_control::money(25),
    };
    pay_fight::end_won_calls(
        &config,
        &mut state,
        &[],
        &book_with_one_ask(site, unit),
        won_at,
        &[won],
    )
    .expect("the call is won");
    let contract = state.organization.as_ref().expect("the book").contracts[0];
    (config, state, contract)
}

/// A command whose choice is `choice`, resolving in `period`.
fn commitment(choice: OrganizerChoice, period: u64) -> OrganizerCommitment {
    OrganizerCommitment {
        command: OrganizerCommand {
            campaign_id: [0; 16],
            actor_id: 1,
            authority_id: [0; 16],
            expected_period: period - 1,
            content_digest: [0; 32],
            resource_digest: [0; 32],
            nonce: [0; 16],
            choice,
            allocation: OrganizerAllocation::None,
            meeting: OrganizerMeetingOrder::default(),
        },
        resolves_period: period,
        commitment_id: [0; 32],
    }
}

/// PF11 (ADR323 F6): until its last period the employer does not cut. In the measured play of 2026-12-17 the own
/// workplace's rate was cut 2.5% at the close of 51 under a contract won at the close of 46; that close is covered.
#[test]
fn the_employer_does_not_cut_until_the_contracts_last_period() {
    let (config, state, contract) = contracted_at_close(46);
    assert_eq!(
        (contract.from_period, contract.last_period),
        (47, 46 + CONTRACT_TERM_PERIODS),
        "a contract won at the close of 46 holds from 47 for 58 periods"
    );
    let own = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let at = |period| pay_fight::contract_dates(&config, &state, period, None);
    assert!(
        at(51).no_cut.contains(&own),
        "the close of 51 is in the contract's term: the employer does not cut"
    );
    assert!(at(46).no_cut.contains(&own) && at(104).no_cut.contains(&own));
    assert!(
        at(45).no_cut.is_empty(),
        "before the period before its first, no contract binds"
    );
    assert!(at(51).renewing.is_empty() && at(104).renewing.is_empty());
}

/// PF11: when the last period has passed with nobody asking, the contract is renewed as it stands, and the
/// employer does not cut at that close; a call at the workplace, the first the organization may put there, or an
/// organizing demand declared there since bargaining opened, ends it instead.
#[test]
fn a_contract_nobody_asks_about_is_renewed_as_it_stands() {
    let (config, mut state, contract) = contracted_at_close(46);
    let own = (
        agency_control::site(agency_control::EMPLOYER),
        agency_control::unit(90),
    );
    let after = contract.last_period + 1;
    let quiet = pay_fight::contract_dates(&config, &state, after, None);
    assert_eq!(quiet.renewing, vec![contract]);
    assert!(
        quiet.no_cut.contains(&own),
        "a renewed contract binds at its close"
    );
    let call = commitment(
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        },
        after,
    );
    let asked = pay_fight::contract_dates(&config, &state, after, Some(&call));
    assert!(
        asked.renewing.is_empty() && asked.no_cut.is_empty(),
        "the organization called: the contract has ended"
    );
    let book = state.organization.as_mut().expect("the book");
    book.organizing_demands = vec![OrganizerOrganizingDemand {
        workplace: terms(),
        period: contract.bargaining_opens(),
    }];
    assert_eq!(contract.bargaining_opens(), contract.last_period - 1);
    let demanded = pay_fight::contract_dates(&config, &state, after, None);
    assert!(
        demanded.renewing.is_empty(),
        "a demand declared since bargaining opened asks for something"
    );
    let book = state.organization.as_mut().expect("the book");
    book.organizing_demands[0].period = contract.bargaining_opens() - 1;
    assert_eq!(
        pay_fight::contract_dates(&config, &state, after, None).renewing,
        vec![contract],
        "a demand before bargaining opened asks nothing of the end"
    );
    pay_fight::renew_contracts(&mut state, &[contract]).expect("the book holds it");
    let renewed = state.organization.as_ref().expect("the book").contracts[0];
    assert_eq!(
        (
            renewed.from_period,
            renewed.last_period,
            renewed.rise_micros_per_hour
        ),
        (
            47,
            104 + CONTRACT_TERM_PERIODS,
            contract.rise_micros_per_hour
        ),
        "the same rise for one more term"
    );
    assert!(
        pay_fight::contract_dates(&config, &state, after + 1, None)
            .no_cut
            .contains(&own),
        "the renewed contract covers the next close"
    );
}

#[test]
fn a_world_that_does_not_weigh_the_pay_fight_keeps_its_bytes() {
    let (catalog, register) = opening();
    assert!(register.pay_fight().is_none());
    assert!(register.canonical_bytes().starts_with(REGISTER_V7));
    let prepared = register.prepare_next(&catalog).expect("the close");
    assert!(prepared.register().pay_fight().is_none());
    assert!(prepared
        .register()
        .canonical_bytes()
        .starts_with(REGISTER_V7));
}

#[test]
fn a_close_weighs_the_call_and_the_world_keeps_the_book_and_the_next_orders() {
    let (catalog, register) = opening();
    let register = register
        .with_pay_fight(&catalog, PayFightRegister::opening(), None)
        .expect("the opening section fits");
    assert!(register.canonical_bytes().starts_with(REGISTER_PAY_FIGHT));
    assert_eq!(register.pay_fight(), Some(&PayFightRegister::opening()));
    let opening_read =
        MaterialWorldRegister::decode_external(&catalog, register.canonical_bytes().to_vec())
            .expect("the opening reads back");
    assert_eq!(opening_read.digest(), register.digest());
    let mut prepared = register.prepare_next(&catalog).expect("the close");
    assert_eq!(
        prepared.register().pay_fight(),
        Some(&PayFightRegister::opening()),
        "the close carries the section until it is weighed"
    );
    let asks = PayFightAsks {
        calls: vec![employer_call(2)],
        ..PayFightAsks::default()
    };
    let outcomes = prepared
        .weigh_pay_fight(&catalog, &asks, &[], &[], &resolver())
        .expect("the weighings of the close");
    assert!(
        outcomes.gave_way.is_empty(),
        "nobody was out, so nobody gives way"
    );
    assert_eq!(
        prepared.weigh_pay_fight(&catalog, &asks, &[], &[], &resolver()),
        Err(MaterialWorldError::Wire),
        "a close is weighed once"
    );
    prepared
        .seal(&catalog, &resolver())
        .expect("the period's world is whole");
    let section = prepared
        .register()
        .pay_fight()
        .expect("the closed world keeps the section");
    let ask = section
        .book()
        .asks()
        .get(&(
            agency_control::site(agency_control::EMPLOYER),
            agency_control::unit(90),
        ))
        .expect("the call fixes what is asked");
    assert_eq!(ask.rate_before, agency_control::money(24_000_000));
    assert_eq!(
        ask.asked_rate,
        agency_control::money(25_200_000),
        "two steps of 250 basis points of $24"
    );
    assert_eq!(ask.since, 2);
    if let Some(orders) = section.orders() {
        assert_eq!(orders.period, 2, "the orders are the next period's");
    }
    let read = MaterialWorldRegister::decode_external_with_resolver(
        &catalog,
        prepared.register().canonical_bytes().to_vec(),
        &resolver(),
    )
    .expect("the closed world reads back");
    assert_eq!(read.digest(), prepared.register().digest());
    assert_eq!(read.pay_fight(), Some(section));
}

#[test]
fn the_section_reads_back_only_from_its_own_bytes() {
    let member = |byte: u8| StaffingMemberId::from_bytes([byte; 32]);
    let orders = PeriodOrders {
        rates: vec![RateOrder {
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            rate: agency_control::money(25_200_000),
        }],
        withheld: vec![
            WithheldOrder {
                member_id: member(1),
                share_bps: 10_000,
            },
            WithheldOrder {
                member_id: member(2),
                share_bps: 10_000,
            },
        ],
        fund_payments: [21, 22]
            .into_iter()
            .map(|household| FundPaymentOrder {
                organization: OrganizationAccountId::from_bytes([96; 32]),
                household: FinalDemandPrincipalId::from_bytes([household; 32]),
                amount: agency_control::money(1_920_000_000),
            })
            .collect(),
        wage_shares: [21, 22]
            .into_iter()
            .map(|household| WageShareOrder {
                payer: FinalDemandPrincipalId::from_bytes([household; 32]),
                organization: OrganizationAccountId::from_bytes([96; 32]),
                share_bps: MEMBER_DUES_BPS,
            })
            .collect(),
        ..PeriodOrders::none(4)
    };
    let section = PayFightRegister::try_new(PayFightBook::default(), Some(orders.clone()))
        .expect("rates, hours withheld, strike pay and dues are the weighings' orders");
    let bytes = pay_fight::encode(&section, 3).expect("the section's bytes");
    assert_eq!(pay_fight::decode(&bytes, 3), Ok(section.clone()));
    assert_eq!(
        pay_fight::encode(&section, 4),
        Err(MaterialWorldError::PeriodMismatch),
        "the orders are for the period after the one closed"
    );
    assert_eq!(
        pay_fight::decode(&bytes, 4),
        Err(MaterialWorldError::PeriodMismatch)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        pay_fight::decode(&trailing, 3),
        Err(MaterialWorldError::Wire)
    );
    let mut unordered = orders.clone();
    unordered.withheld.reverse();
    assert_eq!(
        PayFightRegister::try_new(PayFightBook::default(), Some(unordered)),
        Err(MaterialWorldError::Wire)
    );
    let mut unordered = orders.clone();
    unordered.fund_payments.reverse();
    assert_eq!(
        PayFightRegister::try_new(PayFightBook::default(), Some(unordered)),
        Err(MaterialWorldError::Wire),
        "strike pay is in order of organization and household"
    );
    let mut unordered = orders.clone();
    unordered.wage_shares.reverse();
    assert_eq!(
        PayFightRegister::try_new(PayFightBook::default(), Some(unordered)),
        Err(MaterialWorldError::Wire),
        "dues are in order of household and organization"
    );
    let other = PeriodOrders {
        above_rolls: vec![AboveRollsOrder {
            member_id: member(3),
            hours: 1,
            cause: AboveRollsCause::StruckWork,
        }],
        ..orders
    };
    assert_eq!(
        PayFightRegister::try_new(PayFightBook::default(), Some(other)),
        Err(MaterialWorldError::Wire),
        "the weighings order rates, hours withheld, strike pay and dues, nothing else"
    );
}
