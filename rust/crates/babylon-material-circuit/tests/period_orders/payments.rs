//! Payments to and from a fund, the checks of the orders, their digest, and the proof that no orders close as the
//! older entries do.

use super::support::{self, Period, Refused, ORGANIZATION};
use babylon_circuit_worlds::{
    doubled, ids, Household, Kind, Lasts, Place, Places, Runner, Shock, Workplace, World,
};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::{EconomicLocation, UsDependency};
use babylon_material_circuit::{
    self as engine, AboveRollsCause, AboveRollsOrder, AccountId, AdjustmentReceipt, AdjustmentRule,
    CashTransferPurpose, CircuitAccounting, ClosedMaterialPeriod, CommonHarvestOrder,
    FinalDemandPrincipalId, FloorOrder, FundPaymentOrder, FundPaymentReceipt, MaterialCircuitError,
    MaterialCircuitState, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
    OffTheJobOrder, OrderKind, OrderReceipt, OrderedCloseError, OrganizationAccountId,
    OrganizationPaymentOrder, OrganizationPaymentReceipt, PeriodOrderError, PeriodOrders,
    PublicAccountId, RateOrder, RestartTest, ShareDuesOrder, SiteId, StaffingMemberId,
    StaffingOrder, StaffingOrderKind, StaffingPoolId, WageShareOrder, WageShareReceipt,
    WithheldHoursOrder, WithheldOrder,
};

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
const CLINIC_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
};

fn workers(workplace: Workplace) -> FinalDemandPrincipalId {
    Household::Workers(workplace).principal()
}

/// Period 1 of the fund world, with the organization holding `cash`.
fn funded(cash: Currency) -> Period {
    let mut period = support::opening(&support::fund_world());
    period.state = support::with_organization(&period.state, ORGANIZATION, cash);
    period
}

fn payment(household: FinalDemandPrincipalId, amount: Currency) -> FundPaymentOrder {
    FundPaymentOrder {
        organization: ORGANIZATION,
        household,
        amount,
    }
}

fn paying(period: u64, payments: Vec<FundPaymentOrder>) -> PeriodOrders {
    PeriodOrders {
        fund_payments: payments,
        ..PeriodOrders::none(period)
    }
}

fn dues(payer: FinalDemandPrincipalId, share_bps: u16) -> WageShareOrder {
    WageShareOrder {
        payer,
        organization: ORGANIZATION,
        share_bps,
    }
}

fn sharing(period: u64, shares: Vec<WageShareOrder>) -> PeriodOrders {
    PeriodOrders {
        wage_shares: shares,
        ..PeriodOrders::none(period)
    }
}

fn refused_order(period: &Period, orders: &PeriodOrders) -> Option<PeriodOrderError> {
    match support::close(period, orders) {
        Err(Refused::Close(OrderedCloseError::Order(error))) => Some(error),
        _ => None,
    }
}

/// The index of the transfers of a purpose.
fn indices_of(
    transfers: &[MoneyTransferReceipt],
    wanted: impl Fn(&MoneyTransferPurpose) -> bool,
) -> Vec<usize> {
    transfers
        .iter()
        .enumerate()
        .filter(|(_, transfer)| wanted(&transfer.purpose))
        .map(|(index, _)| index)
        .collect()
}

const MUTUAL_AID: MoneyTransferPurpose = MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid);

#[test]
fn empty_orders_close_as_the_older_entry() {
    let mut runner = Runner::open_world(&World::scene()).expect("the world opens");
    for index in 0..70_u64 {
        if index == 20 {
            runner
                .strike(Shock::HarvestFails, Places::A, Lasts::UntilLifted)
                .expect("the strike holds");
        }
        let rule = match index {
            30 => Some(AdjustmentRule::SeekingInPlace),
            35 => Some(AdjustmentRule::HiringWithinMeans),
            40 => Some(AdjustmentRule::StopWithoutPay),
            45 => Some(AdjustmentRule::RestingPrice),
            50 => Some(AdjustmentRule::OwnerRestart { outlay_periods: 1 }),
            _ => None,
        };
        if let Some(rule) = rule {
            runner.turn_on(rule).expect("the rule turns on");
        }
        let p = support::of_runner(&runner);
        let stop = support::stop_on(&p.catalog);
        let seeking = p
            .catalog
            .market_clearing
            .as_ref()
            .is_some_and(|policy| policy.adjustments.contains(&AdjustmentRule::SeekingInPlace));
        let older = if stop {
            engine::close_material_period_with_standing(&p.catalog, &p.state, &p.standing)
        } else {
            engine::close_material_period(&p.catalog, &p.state)
        }
        .expect("the older entry closes");
        let newer = engine::close_material_period_with_orders(
            &p.catalog,
            &p.state,
            stop.then_some(&p.standing),
            &PeriodOrders::none(p.state.period),
        )
        .expect("the orders entry closes");
        assert!(newer.orders().is_none(), "empty orders are not kept");
        assert_eq!(
            format!("{older:?}"),
            format!("{newer:?}"),
            "period {}: the two closes differ",
            p.state.period
        );
        let digest = if seeking {
            let staff = |closed: &ClosedMaterialPeriod| {
                closed
                    .staff_in_places(&p.catalog, &p.staffing, &p.members, &doubled::places())
                    .expect("places staff")
            };
            let (placed_older, placed_newer) = (staff(&older), staff(&newer));
            assert_eq!(placed_older, placed_newer);
            let finished_older = older
                .finish_with_place_staffing(&p.catalog, &placed_older)
                .expect("the older entry finishes");
            let finished_newer = newer
                .finish_with_place_staffing(&p.catalog, &placed_newer)
                .expect("the orders entry finishes");
            assert_eq!(finished_older, finished_newer);
            assert_eq!(finished_newer.orders, Vec::new());
            Some(
                engine::material_circuit_state_digest(&p.catalog, &finished_newer.state)
                    .expect("the state encodes"),
            )
        } else {
            None
        };
        let result = runner.step().expect("a period closes");
        if let Some(digest) = digest {
            assert_eq!(result.state_digest, digest, "period {}", result.period);
        }
    }
    let mut moves = 0;
    let mut stops = Vec::new();
    let mut restarted = false;
    for result in runner.history() {
        for receipt in &result.receipts.adjustments {
            match receipt {
                AdjustmentReceipt::PlaceMove(_) => moves += 1,
                AdjustmentReceipt::Stop(_) => stops.push(result.period),
                AdjustmentReceipt::Restart(restart) => {
                    restarted |= restart.test == RestartTest::Restarted;
                }
                _ => {}
            }
        }
    }
    assert!(moves >= 1, "the run holds a move of the seekers");
    assert!(
        (41..=70).all(|period| stops.contains(&period)),
        "a stop receipt in every period from 41: {stops:?}"
    );
    assert!(restarted, "the run holds a restart");
}

#[test]
fn the_orders_entry_refuses_the_stop_rule_without_its_memory() {
    let world = World {
        rules: vec![
            AdjustmentRule::HiringWithinMeans,
            AdjustmentRule::SeekingInPlace,
            AdjustmentRule::StopWithoutPay,
        ],
        ..World::scene()
    };
    let period = support::opening(&world);
    assert_eq!(
        engine::close_material_period_with_orders(
            &period.catalog,
            &period.state,
            None,
            &PeriodOrders::none(1)
        )
        .err(),
        Some(OrderedCloseError::Circuit(
            MaterialCircuitError::MarketClearingInvariant
        ))
    );
}

#[test]
fn a_fund_pays_a_household_at_the_opening() {
    let period = funded(support::dollars(500));
    let order = payment(workers(FARM_A), support::dollars(50));
    let closed = support::close(&period, &paying(1, vec![order])).expect("the close");
    let transfers = &closed.transition.money_transfers;
    let aid = indices_of(transfers, |purpose| *purpose == MUTUAL_AID);
    assert_eq!(aid.len(), 1);
    let i = aid[0];
    assert_eq!(
        transfers[i].debit.location,
        MoneyLocation::Cash(AccountId::Organization(ORGANIZATION))
    );
    assert_eq!(transfers[i].debit.delta, support::dollars(-50));
    assert_eq!(
        transfers[i].credit.location,
        MoneyLocation::Cash(AccountId::Household(workers(FARM_A)))
    );
    assert_eq!(transfers[i].credit.delta, support::dollars(50));
    let public = indices_of(transfers, |purpose| {
        *purpose == MoneyTransferPurpose::Cash(CashTransferPurpose::PublicTransfer)
    });
    assert!(!public.is_empty() && public.iter().all(|index| *index < i));
    let first_wage = indices_of(transfers, |purpose| {
        matches!(purpose, MoneyTransferPurpose::WagePayment(_))
    })[0];
    assert!(i < first_wage);
    assert_eq!(
        closed.transition.orders,
        vec![OrderReceipt::FundPayment(FundPaymentReceipt {
            period: 1,
            order,
            transfer_ordinal: u32::try_from(i).expect("small"),
        })]
    );
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(450)
    );
}

#[test]
fn dues_are_a_share_of_pay_net_of_tax() {
    let period = funded(support::dollars(500));
    let order = dues(workers(FARM_A), 1_000);
    let closed = support::close(&period, &sharing(1, vec![order])).expect("the close");
    let transfers = &closed.transition.money_transfers;
    let aid = indices_of(transfers, |purpose| *purpose == MUTUAL_AID);
    assert_eq!(aid.len(), 1);
    let i = aid[0];
    assert_eq!(
        transfers[i].debit.location,
        MoneyLocation::Cash(AccountId::Household(workers(FARM_A)))
    );
    assert_eq!(
        transfers[i].credit.location,
        MoneyLocation::Cash(AccountId::Organization(ORGANIZATION))
    );
    let last_wage = *indices_of(transfers, |purpose| {
        matches!(purpose, MoneyTransferPurpose::WagePayment(_))
    })
    .last()
    .expect("wages are paid");
    assert!(i > last_wage);
    assert_eq!(
        closed.transition.orders,
        vec![OrderReceipt::WageShare(WageShareReceipt {
            period: 1,
            order,
            net_wages: support::dollars(320),
            amount: support::dollars(32),
            transfer_ordinal: Some(u32::try_from(i).expect("small")),
        })]
    );
    let taxes: Vec<_> = closed
        .transition
        .taxes
        .iter()
        .filter(|tax| tax.payer == AccountId::Household(workers(FARM_A)))
        .collect();
    assert_eq!(taxes.len(), 2);
    assert!(taxes
        .iter()
        .all(|tax| tax.taxable_amount == support::dollars(400)));
    let mut assessed: Vec<_> = taxes.iter().map(|tax| tax.assessed).collect();
    assessed.sort();
    assert_eq!(assessed, vec![support::dollars(20), support::dollars(60)]);
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(532)
    );
}

#[test]
fn no_pay_owes_no_dues() {
    let period = funded(support::dollars(500));
    let order = dues(Household::Supported(Place::A).principal(), 1_000);
    let closed = support::close(&period, &sharing(1, vec![order])).expect("the close");
    assert_eq!(
        closed.transition.orders,
        vec![OrderReceipt::WageShare(WageShareReceipt {
            period: 1,
            order,
            net_wages: support::dollars(0),
            amount: support::dollars(0),
            transfer_ordinal: None,
        })]
    );
    assert_eq!(
        indices_of(&closed.transition.money_transfers, |p| *p == MUTUAL_AID),
        Vec::<usize>::new()
    );
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(500)
    );
}

#[test]
fn a_short_fund_is_refused_before_any_money_moves() {
    let period = funded(support::dollars(100));
    let mut both = vec![
        payment(workers(FARM_A), support::dollars(60)),
        payment(workers(CLINIC_A), support::dollars(50)),
    ];
    both.sort_by_key(|order| (order.organization, order.household));
    assert_eq!(
        refused_order(&period, &paying(1, both)),
        Some(PeriodOrderError::FundShort {
            organization: ORGANIZATION,
            cash: support::dollars(100),
            ordered: support::dollars(110),
        })
    );
    support::close(
        &period,
        &paying(1, vec![payment(workers(FARM_A), support::dollars(100))]),
    )
    .expect("exactly the fund's cash closes");
    let mut huge = vec![
        payment(workers(FARM_A), Currency::from_micro_units(i128::MAX)),
        payment(workers(CLINIC_A), Currency::from_micro_units(i128::MAX)),
    ];
    huge.sort_by_key(|order| (order.organization, order.household));
    assert_eq!(
        refused_order(&period, &paying(1, huge)),
        Some(PeriodOrderError::Arithmetic)
    );
}

#[test]
fn a_payment_names_known_accounts_and_a_positive_amount() {
    let period = funded(support::dollars(500));
    let nobody = OrganizationAccountId::from_bytes([41; 32]);
    let stranger = FinalDemandPrincipalId::from_bytes([99; 32]);
    let farm = workers(FARM_A);
    assert_eq!(
        refused_order(
            &period,
            &paying(
                1,
                vec![FundPaymentOrder {
                    organization: nobody,
                    household: farm,
                    amount: support::dollars(1),
                }]
            )
        ),
        Some(PeriodOrderError::UnknownOrganization(nobody))
    );
    assert_eq!(
        refused_order(
            &period,
            &paying(1, vec![payment(stranger, support::dollars(1))])
        ),
        Some(PeriodOrderError::UnknownHousehold(stranger))
    );
    assert_eq!(
        refused_order(
            &period,
            &paying(1, vec![payment(farm, support::dollars(0))])
        ),
        Some(PeriodOrderError::PaymentNotPositive)
    );
    assert_eq!(
        refused_order(
            &period,
            &sharing(
                1,
                vec![WageShareOrder {
                    payer: farm,
                    organization: nobody,
                    share_bps: 500,
                }]
            )
        ),
        Some(PeriodOrderError::UnknownOrganization(nobody))
    );
    assert_eq!(
        refused_order(&period, &sharing(1, vec![dues(stranger, 500)])),
        Some(PeriodOrderError::UnknownHousehold(stranger))
    );
    for share_bps in [0, 10_001] {
        assert_eq!(
            refused_order(&period, &sharing(1, vec![dues(farm, share_bps)])),
            Some(PeriodOrderError::WageShareOutOfRange {
                payer: farm,
                share_bps
            })
        );
    }
}

#[test]
fn orders_of_another_period_are_refused() {
    let period = funded(support::dollars(500));
    assert_eq!(
        refused_order(&period, &PeriodOrders::none(2)),
        Some(PeriodOrderError::WrongPeriod {
            orders: 2,
            opening: 1
        })
    );
}

#[test]
fn orders_out_of_order_are_refused() {
    let period = funded(support::dollars(500));
    let mut households = [workers(FARM_A), workers(CLINIC_A)];
    households.sort();
    let descending = vec![
        payment(households[1], support::dollars(1)),
        payment(households[0], support::dollars(1)),
    ];
    let twice = vec![
        payment(households[0], support::dollars(1)),
        payment(households[0], support::dollars(2)),
    ];
    let shares = vec![dues(households[1], 100), dues(households[0], 100)];
    for orders in [paying(1, descending), paying(1, twice), sharing(1, shares)] {
        assert_eq!(
            refused_order(&period, &orders),
            Some(PeriodOrderError::NotCanonical)
        );
    }
}

#[test]
fn orders_need_a_world_with_money() {
    let mut period = funded(support::dollars(500));
    period.state.accounting = CircuitAccounting::PhysicalControl;
    assert_eq!(
        refused_order(
            &period,
            &paying(1, vec![payment(workers(FARM_A), support::dollars(1))])
        ),
        Some(PeriodOrderError::NotMonetary)
    );
    assert_eq!(refused_order(&period, &PeriodOrders::none(1)), None);
}

#[test]
fn an_order_of_a_kind_not_built_is_refused() {
    let period = funded(support::dollars(500));
    let id = |n: u8| [n; 32];
    let member = StaffingMemberId::from_bytes(id(60));
    let pool = StaffingPoolId::from_bytes(id(61));
    let site = FARM_A.site_id();
    let rows: Vec<(PeriodOrders, OrderKind)> = vec![
        (
            PeriodOrders {
                above_rolls: vec![AboveRollsOrder {
                    member_id: member,
                    hours: 1,
                    cause: AboveRollsCause::Named,
                }],
                ..PeriodOrders::none(1)
            },
            OrderKind::AboveRolls,
        ),
        (
            PeriodOrders {
                floors: vec![FloorOrder {
                    pool_id: pool,
                    site_id: site,
                    unit_id: ids::hours_unit(),
                    persons: 1,
                    paid_hours: 1,
                }],
                ..PeriodOrders::none(1)
            },
            OrderKind::Floor,
        ),
        (
            PeriodOrders {
                moves: vec![StaffingOrder {
                    host_pool: pool,
                    to_member: member,
                    from_pool: pool,
                    from_member: member,
                    persons: 1,
                    kind: StaffingOrderKind::TakenOn,
                }],
                ..PeriodOrders::none(1)
            },
            OrderKind::Staffing,
        ),
    ];
    for (orders, kind) in rows {
        assert_eq!(
            refused_order(&period, &orders),
            Some(PeriodOrderError::NotBuilt(kind))
        );
    }
}

#[test]
fn money_is_conserved_with_payments() {
    let world = support::fund_world();
    let mut period = support::opening(&world);
    period.state = support::with_organization(&period.state, ORGANIZATION, support::dollars(500));
    let supported = Household::Supported(Place::A).principal();
    let total = |state: &MaterialCircuitState| {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            panic!("money");
        };
        economy.book.total_cash_and_reserves().expect("a total")
    };
    let orders_of = |period: u64| PeriodOrders {
        fund_payments: vec![payment(supported, support::dollars(50))],
        wage_shares: vec![dues(workers(FARM_A), 1_000)],
        ..PeriodOrders::none(period)
    };
    let before = total(&period.state);
    let first = support::close(&period, &orders_of(1)).expect("period 1 closes");
    assert_eq!(total(&first.transition.state), before);
    assert_eq!(
        support::cash(
            &first.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(482)
    );
    let second_opening = support::next(&period, &first);
    let second = support::close(&second_opening, &orders_of(2)).expect("period 2 closes");
    assert_eq!(total(&second.transition.state), before);
    let dues_paid = second
        .transition
        .orders
        .iter()
        .find_map(|receipt| match receipt {
            OrderReceipt::WageShare(share) => Some(share.amount),
            _ => None,
        })
        .expect("a receipt of the dues");
    assert_eq!(
        support::cash(
            &second.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        Currency::from_micro_units(
            support::dollars(482).micro_units() - support::dollars(50).micro_units()
                + dues_paid.micro_units()
        )
    );
}

/// One row in each of the twelve lists.
fn sample() -> PeriodOrders {
    let id = |n: u8| [n; 32];
    PeriodOrders {
        period: 5,
        rates: vec![RateOrder {
            site_id: SiteId::from_bytes(id(1)),
            unit_id: babylon_material_circuit::UnitId::from_bytes(id(2)),
            rate: support::dollars(11),
        }],
        withheld: vec![WithheldOrder {
            member_id: StaffingMemberId::from_bytes(id(3)),
            share_bps: 5_000,
        }],
        above_rolls: vec![AboveRollsOrder {
            member_id: StaffingMemberId::from_bytes(id(4)),
            hours: 7,
            cause: AboveRollsCause::StruckWork,
        }],
        floors: vec![FloorOrder {
            pool_id: StaffingPoolId::from_bytes(id(5)),
            site_id: SiteId::from_bytes(id(6)),
            unit_id: babylon_material_circuit::UnitId::from_bytes(id(7)),
            persons: 3,
            paid_hours: 30,
        }],
        moves: vec![StaffingOrder {
            host_pool: StaffingPoolId::from_bytes(id(8)),
            to_member: StaffingMemberId::from_bytes(id(9)),
            from_pool: StaffingPoolId::from_bytes(id(10)),
            from_member: StaffingMemberId::from_bytes(id(11)),
            persons: 2,
            kind: StaffingOrderKind::PlaceTaken,
        }],
        fund_payments: vec![FundPaymentOrder {
            organization: OrganizationAccountId::from_bytes(id(12)),
            household: FinalDemandPrincipalId::from_bytes(id(13)),
            amount: support::dollars(50),
        }],
        wage_shares: vec![WageShareOrder {
            payer: FinalDemandPrincipalId::from_bytes(id(14)),
            organization: OrganizationAccountId::from_bytes(id(15)),
            share_bps: 1_000,
        }],
        organization_payments: vec![OrganizationPaymentOrder {
            organization: OrganizationAccountId::from_bytes(id(16)),
            payee: AccountId::Public(PublicAccountId::from_bytes(id(17))),
            amount: support::dollars(60),
        }],
        withheld_hours: vec![WithheldHoursOrder {
            member_id: StaffingMemberId::from_bytes(id(18)),
            hours: 320,
        }],
        share_dues: vec![ShareDuesOrder {
            payer: FinalDemandPrincipalId::from_bytes(id(19)),
            organization: OrganizationAccountId::from_bytes(id(20)),
            member_id: StaffingMemberId::from_bytes(id(21)),
            hours: 160,
            share_bps: 200,
        }],
        common_harvests: vec![CommonHarvestOrder {
            location: EconomicLocation::Dependency(UsDependency::VirginIslands),
            good_id: engine::GoodId::from_bytes(id(22)),
            unit_id: engine::UnitId::from_bytes(id(23)),
            quantity: 46,
            hours: 520,
        }],
        off_the_job: vec![OffTheJobOrder {
            organization: OrganizationAccountId::from_bytes(id(24)),
            person: id(26),
            member_id: StaffingMemberId::from_bytes(id(25)),
            hours: 160,
            keep: support::dollars(3_165),
        }],
    }
}

/// A value of an id that `sample` does not hold.
fn other(n: u8) -> [u8; 32] {
    [n.wrapping_add(100); 32]
}

/// One change to one field of `sample`.
type Change = (&'static str, fn(&mut PeriodOrders));

/// The period and each field of the rows of `sample`, changed one at a time.
#[allow(
    clippy::too_many_lines,
    reason = "a table of one change for each field of the orders"
)]
fn changes() -> Vec<Change> {
    vec![
        ("period", |o| o.period = 6),
        ("rate.site", |o| {
            o.rates[0].site_id = SiteId::from_bytes(other(1));
        }),
        ("rate.unit", |o| {
            o.rates[0].unit_id = engine::UnitId::from_bytes(other(2));
        }),
        ("rate.rate", |o| o.rates[0].rate = support::dollars(12)),
        ("withheld.member", |o| {
            o.withheld[0].member_id = StaffingMemberId::from_bytes(other(3));
        }),
        ("withheld.share", |o| o.withheld[0].share_bps = 5_001),
        ("above.member", |o| {
            o.above_rolls[0].member_id = StaffingMemberId::from_bytes(other(4));
        }),
        ("above.hours", |o| o.above_rolls[0].hours = 8),
        ("above.cause", |o| {
            o.above_rolls[0].cause = AboveRollsCause::Named;
        }),
        ("floor.pool", |o| {
            o.floors[0].pool_id = StaffingPoolId::from_bytes(other(5));
        }),
        ("floor.site", |o| {
            o.floors[0].site_id = SiteId::from_bytes(other(6));
        }),
        ("floor.unit", |o| {
            o.floors[0].unit_id = engine::UnitId::from_bytes(other(7));
        }),
        ("floor.persons", |o| o.floors[0].persons = 4),
        ("floor.hours", |o| o.floors[0].paid_hours = 31),
        ("move.host", |o| {
            o.moves[0].host_pool = StaffingPoolId::from_bytes(other(8));
        }),
        ("move.to", |o| {
            o.moves[0].to_member = StaffingMemberId::from_bytes(other(9));
        }),
        ("move.from_pool", |o| {
            o.moves[0].from_pool = StaffingPoolId::from_bytes(other(10));
        }),
        ("move.from_member", |o| {
            o.moves[0].from_member = StaffingMemberId::from_bytes(other(11));
        }),
        ("move.persons", |o| o.moves[0].persons = 3),
        ("move.kind", |o| {
            o.moves[0].kind = StaffingOrderKind::TakenOn;
        }),
        ("fund.organization", |o| {
            o.fund_payments[0].organization = OrganizationAccountId::from_bytes(other(12));
        }),
        ("fund.household", |o| {
            o.fund_payments[0].household = FinalDemandPrincipalId::from_bytes(other(13));
        }),
        ("fund.amount", |o| {
            o.fund_payments[0].amount = support::dollars(51);
        }),
        ("share.payer", |o| {
            o.wage_shares[0].payer = FinalDemandPrincipalId::from_bytes(other(14));
        }),
        ("share.organization", |o| {
            o.wage_shares[0].organization = OrganizationAccountId::from_bytes(other(15));
        }),
        ("share.bps", |o| o.wage_shares[0].share_bps = 1_001),
        ("payment.organization", |o| {
            o.organization_payments[0].organization = OrganizationAccountId::from_bytes(other(16));
        }),
        ("payment.payee", |o| {
            o.organization_payments[0].payee = AccountId::Site(SiteId::from_bytes(other(17)));
        }),
        ("payment.amount", |o| {
            o.organization_payments[0].amount = support::dollars(61);
        }),
        ("withheld_hours.member", |o| {
            o.withheld_hours[0].member_id = StaffingMemberId::from_bytes(other(18));
        }),
        ("withheld_hours.hours", |o| o.withheld_hours[0].hours = 321),
        ("share_dues.payer", |o| {
            o.share_dues[0].payer = FinalDemandPrincipalId::from_bytes(other(19));
        }),
        ("share_dues.organization", |o| {
            o.share_dues[0].organization = OrganizationAccountId::from_bytes(other(20));
        }),
        ("share_dues.member", |o| {
            o.share_dues[0].member_id = StaffingMemberId::from_bytes(other(21));
        }),
        ("share_dues.hours", |o| o.share_dues[0].hours = 161),
        ("share_dues.bps", |o| o.share_dues[0].share_bps = 201),
        ("harvest.location", |o| {
            o.common_harvests[0].location = EconomicLocation::Dependency(UsDependency::PuertoRico);
        }),
        ("harvest.good", |o| {
            o.common_harvests[0].good_id = engine::GoodId::from_bytes(other(22));
        }),
        ("harvest.unit", |o| {
            o.common_harvests[0].unit_id = engine::UnitId::from_bytes(other(23));
        }),
        ("harvest.quantity", |o| o.common_harvests[0].quantity = 47),
        ("harvest.hours", |o| o.common_harvests[0].hours = 521),
        ("off_the_job.organization", |o| {
            o.off_the_job[0].organization = OrganizationAccountId::from_bytes(other(24));
        }),
        ("off_the_job.person", |o| {
            o.off_the_job[0].person = other(26);
        }),
        ("off_the_job.member", |o| {
            o.off_the_job[0].member_id = StaffingMemberId::from_bytes(other(25));
        }),
        ("off_the_job.hours", |o| o.off_the_job[0].hours = 161),
        ("off_the_job.keep", |o| {
            o.off_the_job[0].keep = support::dollars(3_166);
        }),
    ]
}

#[test]
fn the_digest_reads_every_order() {
    let digest = engine::period_orders_digest;
    let base = sample();
    let known = digest(&base).expect("a digest");
    let table = changes();
    assert_eq!(table.len(), 46, "the period and the 45 fields of the rows");
    for (name, change) in &table {
        let mut altered = base.clone();
        change(&mut altered);
        assert_ne!(digest(&altered).expect("a digest"), known, "{name}");
    }
    assert_eq!(
        digest(&PeriodOrders::none(5)).expect("a digest"),
        digest(&PeriodOrders::none(5)).expect("a digest")
    );
    assert_ne!(
        digest(&PeriodOrders::none(5)).expect("a digest"),
        digest(&PeriodOrders::none(6)).expect("a digest")
    );
    let mut unordered = base.clone();
    unordered.fund_payments.push(unordered.fund_payments[0]);
    assert_eq!(digest(&unordered), Err(PeriodOrderError::NotCanonical));
    // A member withholds a share of its hours or exact hours, never both (ADR348).
    let mut twice = base.clone();
    twice.withheld_hours[0].member_id = twice.withheld[0].member_id;
    assert_eq!(digest(&twice), Err(PeriodOrderError::NotCanonical));
    let mut both = base;
    both.share_dues[0].payer = both.wage_shares[0].payer;
    both.share_dues[0].organization = both.wage_shares[0].organization;
    assert_eq!(digest(&both), Err(PeriodOrderError::NotCanonical));
}

#[test]
fn the_digest_reads_member_shares_with_or_without_payments() {
    let digest = engine::period_orders_digest;
    let with_shares = sample();
    let mut without = with_shares.clone();
    without.withheld_hours.clear();
    without.share_dues.clear();
    assert_ne!(digest(&with_shares), digest(&without));
    // Without an organization's payments the shares' lists still follow a count of none.
    let mut shares_only = with_shares;
    shares_only.organization_payments.clear();
    let mut neither = without.clone();
    neither.organization_payments.clear();
    assert_ne!(digest(&shares_only), digest(&neither));
    assert_ne!(digest(&shares_only), digest(&without));
}

/// The world's first public account, the county's in these tests.
fn county(state: &MaterialCircuitState) -> AccountId {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the fund world keeps money");
    };
    economy
        .financial
        .locations
        .iter()
        .map(|row| row.account)
        .find(|account| matches!(account, AccountId::Public(_)))
        .expect("the world has a public account")
}

fn bail(payee: AccountId, amount: Currency) -> OrganizationPaymentOrder {
    OrganizationPaymentOrder {
        organization: ORGANIZATION,
        payee,
        amount,
    }
}

#[test]
fn an_organization_pays_the_county_at_the_opening_before_strike_pay() {
    let period = funded(support::dollars(500));
    let county = county(&period.state);
    let paid = bail(county, support::dollars(120));
    let strike_pay = payment(workers(FARM_A), support::dollars(50));
    let orders = PeriodOrders {
        organization_payments: vec![paid],
        fund_payments: vec![strike_pay],
        ..PeriodOrders::none(1)
    };
    let closed = support::close(&period, &orders).expect("the close");
    let transfers = &closed.transition.money_transfers;
    let organization = indices_of(transfers, |purpose| {
        *purpose == MoneyTransferPurpose::Cash(CashTransferPurpose::OrganizationPayment)
    });
    assert_eq!(organization.len(), 1);
    let i = organization[0];
    assert_eq!(
        transfers[i].debit.location,
        MoneyLocation::Cash(AccountId::Organization(ORGANIZATION))
    );
    assert_eq!(transfers[i].debit.delta, support::dollars(-120));
    assert_eq!(transfers[i].credit.location, MoneyLocation::Cash(county));
    assert_eq!(transfers[i].credit.delta, support::dollars(120));
    let aid = indices_of(transfers, |purpose| *purpose == MUTUAL_AID);
    assert!(
        aid.iter().all(|index| i < *index),
        "bail is paid before strike pay"
    );
    assert_eq!(
        closed.transition.orders[0],
        OrderReceipt::OrganizationPayment(OrganizationPaymentReceipt {
            period: 1,
            order: paid,
            transfer_ordinal: u32::try_from(i).expect("small"),
        })
    );
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(330)
    );
    // The county's cash moves by the period's other flows too; the bail is among its receipts.
    assert!(transfers
        .iter()
        .any(|row| row.credit.location == MoneyLocation::Cash(county)
            && row.credit.delta == support::dollars(120)));
}

#[test]
fn an_organization_pays_only_an_account_that_is_not_a_household_or_an_organization() {
    let period = funded(support::dollars(500));
    let farm = AccountId::Household(workers(FARM_A));
    let itself = AccountId::Organization(ORGANIZATION);
    let unknown = AccountId::Public(PublicAccountId::from_bytes([77; 32]));
    for payee in [farm, itself, unknown] {
        let orders = PeriodOrders {
            organization_payments: vec![bail(payee, support::dollars(10))],
            ..PeriodOrders::none(1)
        };
        assert_eq!(
            refused_order(&period, &orders),
            Some(PeriodOrderError::PayeeNotPayable(payee)),
            "{payee:?}"
        );
    }
    let county = county(&period.state);
    let orders = PeriodOrders {
        organization_payments: vec![bail(county, support::dollars(0))],
        ..PeriodOrders::none(1)
    };
    assert_eq!(
        refused_order(&period, &orders),
        Some(PeriodOrderError::PaymentNotPositive)
    );
}

#[test]
fn bail_and_strike_pay_together_may_not_pass_the_organization_cash() {
    let period = funded(support::dollars(100));
    let county = county(&period.state);
    let orders = PeriodOrders {
        organization_payments: vec![bail(county, support::dollars(80))],
        fund_payments: vec![payment(workers(FARM_A), support::dollars(30))],
        ..PeriodOrders::none(1)
    };
    assert_eq!(
        refused_order(&period, &orders),
        Some(PeriodOrderError::FundShort {
            organization: ORGANIZATION,
            cash: support::dollars(100),
            ordered: support::dollars(110),
        })
    );
}
