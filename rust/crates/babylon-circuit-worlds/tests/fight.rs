//! A world asks for the pay fight at its opening (Task 2 of the pay fight's Part One).

use babylon_circuit_worlds::doubled::{self, Figures, Scale, World, OPENING_MONEY};
use babylon_circuit_worlds::fight::organization::OrganizationStanding;
use babylon_circuit_worlds::fight::world;
use babylon_circuit_worlds::fight::{Employers, Fight, FightOpening, Line, OrganizationOpening};
use babylon_circuit_worlds::ids::{self, OrganizationSlot};
use babylon_circuit_worlds::{
    Kind, Lasts, OpeningPush, Place, Places, Pushed, Runner, RunnerError, Shock, Workplace,
    WorldError,
};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, AdjustmentRule, CircuitAccounting, OrganizationAccountId,
};
use std::error::Error;
use std::fmt::Write;

type TestResult = Result<(), Box<dyn Error>>;

const SHOP_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Shop,
};
const CLINIC_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
};

fn dollars(value: i128) -> Currency {
    Currency::from_micro_units(value * 1_000_000)
}

fn seekers() -> World {
    World {
        rules: vec![AdjustmentRule::SeekingInPlace],
        ..World::scene()
    }
}

fn yours(fund: Currency) -> FightOpening {
    FightOpening {
        organizations: vec![OrganizationOpening {
            line: Line::Yours,
            fund,
            members: vec![],
        }],
        employers: Employers::ByTheirCount,
    }
}

fn none() -> FightOpening {
    FightOpening {
        organizations: vec![],
        employers: Employers::ByTheirCount,
    }
}

/// The organization accounts of an opening state with their cash, in the book's order.
fn organization_cash(
    world: &World,
) -> Result<Vec<(OrganizationAccountId, Currency)>, Box<dyn Error>> {
    let state = doubled::opening_state_of(world)?;
    let CircuitAccounting::Monetary(circuit) = &state.accounting else {
        return Err("a physical-control state".into());
    };
    Ok(circuit
        .book
        .cash_accounts()
        .filter_map(|(id, cash)| match id {
            AccountId::Organization(id) => Some((*id, *cash)),
            _ => None,
        })
        .collect())
}

fn other_cash(world: &World) -> Result<Vec<(AccountId, Currency)>, Box<dyn Error>> {
    let state = doubled::opening_state_of(world)?;
    let CircuitAccounting::Monetary(circuit) = &state.accounting else {
        return Err("a physical-control state".into());
    };
    Ok(circuit
        .book
        .cash_accounts()
        .filter(|(id, _)| !matches!(id, AccountId::Organization(_)))
        .map(|(id, cash)| (*id, *cash))
        .collect())
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").ok();
        hex
    })
}

/// A world that does not ask steps as before: digests pinned from a run of the code before Task 2.
const SCENE_34: &str = "9a73be9ecb993e3c93ea9a4971e34db5cbf51d30aded15fa14087a6a57dd7cee";
const DOWN_FUND_P2_34: &str = "84c118b0f1df04a8b1c531aa91fcd27fb456877d3da47929a689917221b7d867";

#[test]
fn a_world_that_does_not_ask_steps_as_before() -> TestResult {
    let mut scene = Runner::open_world(&World::scene())?;
    let mut down = Runner::open_world(&World {
        rules: World::switches_at(Scale::Small).to_vec(),
        ..World::scene()
    })?;
    down.strike(Shock::HarvestFails, Places::Both, Lasts::UntilLifted)?;
    for _ in 0..34 {
        scene.step()?;
        down.step()?;
    }
    for runner in [&scene, &down] {
        for result in runner.history() {
            assert!(result.fight.is_none(), "period {}", result.period);
            assert!(
                result.receipts.orders.is_empty(),
                "period {}",
                result.period
            );
        }
    }
    let last = |r: &Runner| {
        r.history()
            .last()
            .map(|p| hex(&p.state_digest))
            .unwrap_or_default()
    };
    eprintln!(
        "scene 34: {}\ndown fund-P2 34: {}",
        last(&scene),
        last(&down)
    );
    assert_eq!(last(&scene), SCENE_34);
    assert_eq!(last(&down), DOWN_FUND_P2_34);
    Ok(())
}

#[test]
fn a_fight_world_opens_its_kept_accounts() -> TestResult {
    let world = seekers().with_fight(yours(dollars(500)));
    let state = doubled::opening_state_of(&world)?;
    let CircuitAccounting::Monetary(circuit) = &state.accounting else {
        return Err("a physical-control state".into());
    };
    let opened = organization_cash(&world)?;
    let expected: Vec<_> = (0..17)
        .map(|i| -> Result<_, Box<dyn Error>> {
            let id = ids::organization_account(OrganizationSlot::new(i)?);
            Ok((id, if i == 0 { dollars(500) } else { dollars(0) }))
        })
        .collect::<Result<_, _>>()?;
    assert_eq!(opened, expected);
    for (id, _) in &expected {
        assert!(
            circuit
                .financial
                .locations
                .iter()
                .any(|row| row.account == AccountId::Organization(*id)),
            "a location for {id:?}"
        );
    }
    assert_eq!(
        circuit.book.total_cash_and_reserves()?.micro_units(),
        OPENING_MONEY + 500_000_000
    );
    assert_eq!(other_cash(&world)?, other_cash(&seekers())?);

    let empty = seekers().with_fight(none());
    let kept = organization_cash(&empty)?;
    assert_eq!(kept.len(), 16);
    for (i, (id, cash)) in kept.iter().enumerate() {
        assert_eq!(*id, ids::organization_account(OrganizationSlot::new(i)?));
        assert_eq!(cash.micro_units(), 0);
    }
    let state = doubled::opening_state_of(&empty)?;
    let CircuitAccounting::Monetary(circuit) = &state.accounting else {
        return Err("a physical-control state".into());
    };
    assert_eq!(
        circuit.book.total_cash_and_reserves()?.micro_units(),
        OPENING_MONEY
    );
    Ok(())
}

#[test]
fn a_fight_world_without_seekers_is_refused() -> TestResult {
    let refused = Runner::open_world(&World::scene().with_fight(none()));
    assert!(
        matches!(
            refused,
            Err(RunnerError::World(WorldError::FightNeedsSeekers))
        ),
        "no seekers"
    );
    let many = |count: usize| FightOpening {
        organizations: (0..count)
            .map(|_| OrganizationOpening {
                line: Line::Other,
                fund: dollars(0),
                members: vec![],
            })
            .collect(),
        employers: Employers::ByTheirCount,
    };
    Runner::open_world(&seekers().with_fight(many(72)))?;
    let too_many = doubled::opening_state_of(&seekers().with_fight(many(73)));
    assert!(matches!(too_many, Err(WorldError::TooManyOrganizations)));
    Ok(())
}

#[test]
fn a_fight_world_with_empty_orders_steps_as_the_same_world_without_orders() -> TestResult {
    let world = World::scene_with_fight();
    let mut runner = Runner::open_world(&world)?;
    let catalog =
        doubled::catalog_of(&world, &Figures::OPENING, &[AdjustmentRule::SeekingInPlace])?;
    let mut state = doubled::opening_state_of(&world)?;
    let (_, mut staffing) = doubled::staffing_of(&world)?;
    let mut members = doubled::pool_members_of(&world)?;
    for _ in 0..34 {
        let result = runner.step()?.clone();
        let closed =
            engine::close_material_period(&catalog, &state).map_err(|e| format!("{e:?}"))?;
        let placed = closed
            .staff_in_places(&catalog, &staffing, &members, &doubled::places())
            .map_err(|e| format!("{e:?}"))?;
        let transition = closed
            .finish_with_place_staffing(&catalog, &placed)
            .map_err(|e| format!("{e:?}"))?;
        let digest = engine::material_circuit_state_digest(&catalog, &transition.state)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(digest, result.state_digest, "period {}", result.period);
        let fight = result
            .fight
            .as_ref()
            .ok_or("a fight world records its fight")?;
        assert!(
            fight.orders.is_empty() && fight.payments.is_empty(),
            "period {}",
            result.period
        );
        assert_eq!(
            fight.orders_digest,
            engine::period_orders_digest(&fight.orders).map_err(|e| format!("{e}"))?
        );
        (state, staffing, members) = (transition.state, placed.state, placed.members);
    }
    Ok(())
}

#[test]
fn money_and_people_are_conserved_with_accounts() -> TestResult {
    let mut runner = Runner::open_world(&seekers().with_fight(yours(dollars(500))))?;
    runner.strike(Shock::HarvestFails, Places::Both, Lasts::UntilLifted)?;
    for _ in 0..60 {
        let result = runner.step()?.clone();
        let period = result.period;
        assert_eq!(
            result.summary.total_money,
            OPENING_MONEY + 500_000_000,
            "period {period}"
        );
        assert_eq!(result.summary.persons, 80, "period {period}");
        let fight = result
            .fight
            .as_ref()
            .ok_or("a fight world records its fight")?;
        assert_eq!(fight.organizations.len(), 17, "period {period}");
        for (slot, (organization, cash)) in fight.organizations.iter().enumerate() {
            let account = ids::organization_account(OrganizationSlot::new(slot)?);
            assert_eq!(organization.account, account, "period {period}");
            let held = result
                .closing
                .cash
                .iter()
                .find(|(id, _)| *id == AccountId::Organization(account))
                .map(|(_, cash)| *cash)
                .ok_or("an organization account in the closing cash")?;
            assert_eq!(held, *cash, "period {period}");
            if slot == 0 {
                assert_eq!(held, dollars(500), "period {period}");
                assert_eq!(organization.line, Line::Yours);
                assert_eq!(
                    organization.standing,
                    OrganizationStanding::Alive { since: 1 }
                );
            } else {
                assert_eq!(held, dollars(0), "period {period}");
                assert_eq!(organization.line, Line::Founded);
                assert_eq!(organization.standing, OrganizationStanding::Kept);
            }
        }
    }
    Ok(())
}

#[test]
fn a_step_of_pay_is_a_dollar_or_a_fortieth_of_the_wage() {
    assert_eq!(world::pay_step(&World::scene(), SHOP_A), dollars(1));
    let national = World {
        scale: Scale::National,
        ..World::scene()
    };
    assert_eq!(world::pay_step(&national, SHOP_A).micro_units(), 250_000);
    let higher = World {
        scale: Scale::National,
        pushed: Some(Pushed {
            push: OpeningPush::HigherPay,
            places: Places::Both,
        }),
        ..World::scene()
    };
    assert_eq!(world::pay_step(&higher, CLINIC_A).micro_units(), 275_000);
    assert_eq!(world::pay_step(&higher, SHOP_A).micro_units(), 250_000);
}

#[test]
fn a_world_without_the_fight_is_absent() {
    assert_eq!(World::scene().fight, Fight::Absent);
}
