use super::*;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    LaborCompensation, PlaceMoveReceipt, StaffingMemberBinding, StaffingMemberId, StaffingPoolId,
    UnitId,
};

fn county(geoid: &str) -> Place {
    format!("county:{geoid}").parse().expect("a county")
}

fn home(id: u8) -> Home {
    Home::from_bytes([id; 32])
}

fn site(id: u8) -> SiteId {
    SiteId::from_bytes([id; 32])
}

fn member(
    id: u8,
    workplace: u8,
    household: u8,
    employed: u64,
    reserve: u64,
) -> StaffingMemberReceipt {
    StaffingMemberReceipt {
        period: 1,
        pool_id: StaffingPoolId::from_bytes([workplace; 32]),
        site_id: site(workplace),
        unit_id: UnitId::from_bytes([1; 32]),
        member: StaffingMemberBinding::from_living_force(
            StaffingMemberId::from_bytes([id; 32]),
            home(household),
            county(if household == 1 { "26125" } else { "26163" }),
            employed + reserve,
        ),
        hours_per_person: 8,
        opening_employed: employed,
        opening_reserve: reserve,
        hires: 0,
        separations: 0,
        closing_employed: employed,
        closing_reserve: reserve,
        next_opening_hours: employed * 8,
    }
}

fn use_of(row: &StaffingMemberReceipt, amount: i128, idle: u64) -> MemberLaborUseReceipt {
    let money = Currency::from_micro_units;
    let hours = row.opening_employed * 8;
    MemberLaborUseReceipt {
        member_id: row.member.member_id(),
        site_id: row.site_id,
        unit_id: row.unit_id,
        payee: row.member.household_id(),
        compensation: if amount == 0 {
            LaborCompensation::WorkingOwner
        } else {
            LaborCompensation::Wage(money(amount))
        },
        period: 1,
        available_hours: hours,
        planned_hours: hours,
        unplanned_hours: 0,
        attended_hours: hours,
        unattended_hours: 0,
        production_hours: hours - idle,
        handling_hours: 0,
        maintenance_hours: 0,
        installation_hours: 0,
        idle_hours: idle,
        accrued_wages: money(i128::from(hours) * amount),
        production_wages: money(i128::from(hours - idle) * amount),
        handling_wages: money(0),
        maintenance_wages: money(0),
        installation_wages: money(0),
        idle_wages: money(i128::from(idle) * amount),
    }
}

struct Case {
    places: Places,
    staff: [StaffingMemberReceipt; 3],
    attendance: [MemberLaborUseReceipt; 3],
    labor: [LaborUseReceipt; 2],
    moves: [AdjustmentReceipt; 1],
}

impl Case {
    fn read(&self) -> Result<Table> {
        self.places
            .table(1, &self.staff, &self.attendance, &self.labor, &self.moves)
    }
}

/// Synthetic commute from Oakland to Wayne. A second Wayne workplace takes a seeker from the same
/// Oakland household. The new member joins the roster after this period's work was performed.
fn case() -> Case {
    let places = Places::new(
        [(home(1), county("26125")), (home(2), county("26163"))],
        [(site(1), county("26163")), (site(2), county("26163"))],
    )
    .expect("places");
    let from = member(1, 1, 1, 1, 1);
    let owner = member(2, 1, 2, 1, 0);
    let host = member(3, 2, 1, 0, 0);
    let labor = |id, hours, wage, idle| LaborUseReceipt {
        period: 1,
        site_id: site(id),
        unit_id: from.unit_id,
        available_hours: hours,
        planned_hours: hours,
        unplanned_hours: 0,
        funded_hours: wage,
        unfunded_hours: 0,
        non_wage_hours: hours - wage,
        used_hours: hours - idle,
        paid_idle_hours: idle,
        unpaid_idle_hours: 0,
    };
    Case {
        places,
        labor: [labor(1, 16, 8, 2), labor(2, 0, 0, 0)],
        moves: [AdjustmentReceipt::PlaceMove(PlaceMoveReceipt {
            period: 1,
            host_pool: host.pool_id,
            host_member: host.member.member_id(),
            from_pool: from.pool_id,
            from_member: from.member.member_id(),
            household_id: home(1),
            persons: 1,
            covered_age: None,
        })],
        attendance: [
            use_of(&owner, 0, 0),
            use_of(&host, 10, 0),
            use_of(&from, 10, 2),
        ],
        staff: [from, owner, host],
    }
}

#[test]
fn work_belongs_to_each_household_even_at_a_shared_workplace() {
    let mut input = case();
    let rows = input.read().expect("balanced cells");
    let wayne = county("26163");
    assert_eq!(rows.len(), 2);
    assert_eq!(totals(1, &rows), (3, 0));
    assert_eq!(
        rows[&(home(1), county("26125"), wayne)],
        Work {
            employed: 2,
            reserve: 0,
            worked_hours: 6,
            idle_hours: 2,
            accrued_micro_units: 80,
        }
    );
    assert_eq!(
        rows[&(home(2), wayne, wayne)],
        Work {
            employed: 1,
            reserve: 0,
            worked_hours: 8,
            idle_hours: 0,
            accrued_micro_units: 0,
        }
    );
    input.staff.reverse();
    input.attendance.reverse();
    input.labor.reverse();
    assert_eq!(input.read(), Ok(rows));
}

#[test]
fn the_household_and_workplace_must_both_be_known() {
    let mut input = case();
    input.places.households.insert(home(1), county("26163"));
    assert_eq!(input.read(), Err("staffing identity"));
    let mut input = case();
    input.places.workplaces.remove(&site(2));
    assert_eq!(input.read(), Err("staffing identity"));
}

#[test]
fn a_move_keeps_both_the_household_and_the_workplace_area() {
    let mut input = case();
    let AdjustmentReceipt::PlaceMove(moved) = &mut input.moves[0] else {
        unreachable!()
    };
    moved.household_id = home(2);
    assert_eq!(
        input.read(),
        Err("move outside household or workplace area")
    );
    let mut input = case();
    input.places.workplaces.insert(site(2), county("26125"));
    assert_eq!(
        input.read(),
        Err("move outside household or workplace area")
    );
}

#[test]
fn time_matches_worked_hours_and_each_attendance_occurs_once() {
    let mut input = case();
    input.labor[0].used_hours = 16;
    assert_eq!(input.read(), Err("workplace time"));
    let mut input = case();
    input.attendance[1] = input.attendance[0].clone();
    assert_eq!(input.read(), Err("unmatched attendance"));
    let mut input = case();
    input.attendance[2].payee = home(2);
    assert_eq!(input.read(), Err("attendance identity"));
}
