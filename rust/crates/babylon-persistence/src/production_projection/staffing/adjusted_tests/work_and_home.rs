//! Test-only reading of one authenticated national period. A member is a household share of a
//! workplace, not a person. The period's hours are distinct from the roster after staffing.
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AdjustmentReceipt, FinalDemandPrincipalId, LaborUseReceipt, MemberLaborUseReceipt, SiteId,
    StaffingMemberReceipt,
};
use babylon_tick::material_world::PlaceMoves;
use std::collections::BTreeMap;

type Home = FinalDemandPrincipalId;
type Place = EconomicLocation;
type Result<T> = std::result::Result<T, &'static str>;
/// The principal and its residence precede the workplace location.
type Key = (Home, Place, Place);
type Table = BTreeMap<Key, Work>;

pub(super) struct Places {
    households: BTreeMap<Home, Place>,
    workplaces: BTreeMap<SiteId, Place>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Work {
    pub(super) employed: u64,
    pub(super) reserve: u64,
    pub(super) worked_hours: u64,
    pub(super) idle_hours: u64,
    pub(super) accrued_micro_units: i128,
}

fn add(value: &mut u64, n: u64) -> Result<()> {
    *value = value.checked_add(n).ok_or("hour or population overflow")?;
    Ok(())
}

impl Places {
    pub(super) fn new(
        households: impl IntoIterator<Item = (Home, Place)>,
        sites: impl IntoIterator<Item = (SiteId, Place)>,
    ) -> Result<Self> {
        let mut homes = BTreeMap::new();
        let mut workplaces = BTreeMap::new();
        for (principal, residence) in households {
            if homes.insert(principal, residence).is_some() {
                return Err("duplicate household");
            }
        }
        for (site, destination) in sites {
            if workplaces.insert(site, destination).is_some() {
                return Err("duplicate site");
            }
        }
        Ok(Self {
            households: homes,
            workplaces,
        })
    }

    /// The receipt decoder has already checked strike deductions, attrition and wage accruals.
    /// Read actual attendance once, using the receipt before moves and the graph count after them.
    pub(super) fn table(
        &self,
        period: u64,
        staff: &[StaffingMemberReceipt],
        attendance: &[MemberLaborUseReceipt],
        labor: &[LaborUseReceipt],
        adjustments: &[AdjustmentReceipt],
    ) -> Result<Table> {
        if staff.is_empty() || attendance.len() != staff.len() {
            return Err("incomplete national workforce");
        }
        let mut members = BTreeMap::new();
        for row in staff {
            row.validate().map_err(|_| "staffing invariant")?;
            let member = &row.member;
            if row.period != period
                || self.households.get(&member.household_id()) != Some(&member.residence())
                || !self.workplaces.contains_key(&row.site_id)
                || members.insert(member.member_id(), row).is_some()
            {
                return Err("staffing identity");
            }
        }
        for entry in adjustments {
            let AdjustmentReceipt::PlaceMove(m) = entry else {
                continue;
            };
            let from = members.get(&m.from_member).ok_or("missing source")?;
            let to = members.get(&m.host_member).ok_or("missing host")?;
            if m.period != period
                || m.persons == 0
                || m.from_member == m.host_member
                || (from.pool_id, to.pool_id) != (m.from_pool, m.host_pool)
                || from.member.household_id() != m.household_id
                || to.member.household_id() != m.household_id
                || self.workplaces.get(&from.site_id) != self.workplaces.get(&to.site_id)
            {
                return Err("move outside household or workplace area");
            }
        }
        let moves = PlaceMoves::new(adjustments).map_err(|_| "move arithmetic")?;
        let mut by_workplace = BTreeMap::new();
        let mut force = BTreeMap::new();
        let mut table = Table::new();
        for row in attendance {
            row.validate().map_err(|_| "attendance invariant")?;
            let claim = members
                .remove(&row.member_id)
                .ok_or("unmatched attendance")?;
            if row.period != period
                || (row.site_id, row.unit_id, row.payee)
                    != (claim.site_id, claim.unit_id, claim.member.household_id())
            {
                return Err("attendance identity");
            }
            let destination = *self
                .workplaces
                .get(&row.site_id)
                .ok_or("missing workplace")?;
            let key = (row.payee, claim.member.residence(), destination);
            let (employed, reserve) = moves.closing(claim).map_err(|_| "unbalanced move")?;
            let worked = row
                .attended_hours
                .checked_sub(row.idle_hours)
                .ok_or("idle hours")?;
            add(force.entry(key).or_default(), claim.member.labor_force())?;
            add(
                by_workplace.entry((row.site_id, row.unit_id)).or_default(),
                worked,
            )?;
            let cell = table.entry(key).or_default();
            add(&mut cell.employed, employed)?;
            add(&mut cell.reserve, reserve)?;
            add(&mut cell.worked_hours, worked)?;
            add(&mut cell.idle_hours, row.idle_hours)?;
            cell.accrued_micro_units = cell
                .accrued_micro_units
                .checked_add(row.accrued_wages.micro_units())
                .ok_or("wage overflow")?;
        }
        for row in labor {
            if row.period != period
                || by_workplace.remove(&(row.site_id, row.unit_id)) != Some(row.used_hours)
            {
                return Err("workplace time");
            }
        }
        if !members.is_empty() || !by_workplace.is_empty() {
            return Err("unmatched work");
        }
        for (key, work) in &table {
            if work.employed.checked_add(work.reserve) != force.remove(key) {
                return Err("household workforce");
            }
        }
        table.retain(|_, work| work != &Work::default());
        Ok(table)
    }
}

pub(super) fn totals(period: u64, work: &Table) -> (u64, u64) {
    let hours: u64 = work.values().map(|cell| cell.worked_hours).sum();
    assert!(hours > 0, "the national game used labor");
    let away: u64 = work
        .iter()
        .filter(|((_, home, workplace), _)| home != workplace)
        .map(|(_, cell)| cell.worked_hours)
        .sum();
    let wayne = "county:26163"
        .parse::<babylon_kernel::economic_location::EconomicLocation>()
        .expect("Wayne");
    let outgoing: u64 = work
        .iter()
        .filter(|((_, home, workplace), _)| *home == wayne && *workplace != wayne)
        .map(|(_, cell)| cell.worked_hours)
        .sum();
    let incoming: u64 = work
        .iter()
        .filter(|((_, home, workplace), _)| *home != wayne && *workplace == wayne)
        .map(|(_, cell)| cell.worked_hours)
        .sum();
    println!("WORK AND HOME {period}: {hours} hours, {away} outside home, Wayne outgoing {outgoing}, incoming {incoming}");
    (
        work.values().map(|cell| cell.employed).sum(),
        work.values().map(|cell| cell.reserve).sum(),
    )
}

#[cfg(test)]
mod tests;
