//! The site a business builds before it has more machines than it ever had room for (D261230-a-new-site-takes-time).
//!
//! A workplace has room for the machines it opened with and for each it has built a site for since. The room stays
//! when machines wear out or the business shrinks, so a machine that only fills the room is put in as before. A machine
//! past the room waits for its site: it is ordered, paid for and brought in as any other, but nobody can put it in
//! until the site's turns are up. Its money is out for all of them. The turns are the trade's, named by the catalog
//! for each process; a process it does not name builds no site.

use super::growth::MachineSize;
use super::Result;
use crate::{
    EquipmentPosition, InstallationId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    PendingInstallation, ProcessId, ProductiveEquipment,
};
use babylon_kernel::content_digest;

/// The turns from the start of a site to the first turn its machines run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteTurns {
    pub process_id: ProcessId,
    /// 0 for a process that puts more machines in as fast as others.
    pub turns: u16,
}

/// The most turns a site may take: twenty years.
pub const MAX_SITE_TURNS: u16 = 260;

/// The installation of the machines one process waits on a site for, from the period the site is begun in.
#[must_use]
pub fn equipment_site_installation_id(period: u64, process: ProcessId) -> InstallationId {
    let mut bytes = b"babylon.equipment-site-installation.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&process.as_bytes());
    InstallationId::from_bytes(content_digest::sha256_of(&bytes))
}

impl PendingInstallation {
    /// Whether its machines stand past the room their workplace had.
    #[must_use]
    pub fn on_a_new_site(&self) -> bool {
        self.id == equipment_site_installation_id(self.started_period, self.process_id)
    }
}

impl ProductiveEquipment {
    /// The turns a site of the process takes; 0 where it builds none.
    #[must_use]
    pub fn turns_of_a_site(&self, process: ProcessId) -> u64 {
        self.site_turns
            .binary_search_by_key(&process, |row| row.process_id)
            .map_or(0, |index| u64::from(self.site_turns[index].turns))
    }

    /// Whether one more machine of the process is a big thing: reckoned over a year before it is bought, and put in
    /// past the room only once its site's turns are up.
    #[must_use]
    pub fn builds_big_things(&self, process: ProcessId) -> bool {
        self.site_turns
            .binary_search_by_key(&process, |row| row.process_id)
            .is_ok()
    }

    /// Whether an installation still waits for its site in `period`. In the last of the site's turns its machines are
    /// put in, so that they run once the turns are up.
    #[must_use]
    pub fn waits_for_its_site(&self, installation: &PendingInstallation, period: u64) -> bool {
        installation.on_a_new_site()
            && period.saturating_add(1)
                < installation
                    .started_period
                    .saturating_add(self.turns_of_a_site(installation.process_id))
    }
}

/// The room of one workplace for the machines of one process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// The machines it has room for today.
    pub open: u64,
    /// The machines on sites not finished yet.
    pub building: u64,
}

impl Room {
    /// The room of a process, or `None` where it builds no site. `opening` is the machines it opened with.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn of(
        content: &ProductiveEquipment,
        position: &EquipmentPosition,
        process: ProcessId,
        opening: u64,
    ) -> Result<Option<Self>> {
        if content.turns_of_a_site(process) == 0 {
            return Ok(None);
        }
        let whole = position
            .rooms
            .binary_search_by_key(&process, |row| row.process_id)
            .map_or(opening, |index| position.rooms[index].units);
        let lo = position
            .pending
            .partition_point(|row| row.process_id < process);
        let hi = position
            .pending
            .partition_point(|row| row.process_id <= process);
        let building = position.pending[lo..hi]
            .iter()
            .filter(|row| row.on_a_new_site())
            .try_fold(0_u64, |sum, row| sum.checked_add(row.units))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(Some(Self {
            open: whole.saturating_sub(building),
            building,
        }))
    }

    /// The machines it has room for once its sites are finished.
    #[must_use]
    pub const fn whole(self) -> u64 {
        self.open.saturating_add(self.building)
    }

    /// The machines to hold in all, those on sites with them, for a business that wants `wanted`: a machine that wears
    /// out in the room of today is replaced even where the machines on the sites already make up the number.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn held_for(self, wanted: u64) -> Result<u64> {
        wanted
            .min(self.open)
            .checked_add(self.building)
            .map(|held| held.max(wanted))
            .ok_or(MaterialCircuitError::Arithmetic)
    }

    /// Of `units` begun beside `standing` in the room of today, those that need a site.
    #[must_use]
    pub const fn past(self, standing: u64, units: u64) -> u64 {
        units.saturating_sub(self.open.saturating_sub(standing))
    }
}

/// `wanted` machines as those to hold in all, where the process builds sites; else `wanted`.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn held_for(room: Option<Room>, wanted: u64) -> Result<u64> {
    room.map_or(Ok(wanted), |room| room.held_for(wanted))
}

/// Keeps the room a process has once `units` more machines stand on a site.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn begin(
    position: &mut EquipmentPosition,
    process: ProcessId,
    room: Room,
    units: u64,
) -> Result<()> {
    let whole = room
        .whole()
        .checked_add(units)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    match position
        .rooms
        .binary_search_by_key(&process, |row| row.process_id)
    {
        Ok(index) => position.rooms[index].units = whole,
        Err(index) => position.rooms.insert(
            index,
            MachineSize {
                process_id: process,
                units: whole,
            },
        ),
    }
    Ok(())
}

/// Whether the rooms and the sites stand on the catalog: a room only for a process that builds sites, once and in
/// order, and no more machines on sites than its room holds.
///
/// # Errors
/// `EquipmentInvariant` for rooms that do not.
pub(crate) fn validate_rooms(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<()> {
    let position = super::position(state);
    let built = |process: ProcessId| {
        catalog
            .equipment_content()
            .is_some_and(|content| content.turns_of_a_site(process) > 0)
    };
    let whole = |process: ProcessId| {
        position
            .rooms
            .binary_search_by_key(&process, |row| row.process_id)
            .map_or(0, |index| position.rooms[index].units)
    };
    let mut building = std::collections::BTreeMap::<ProcessId, u64>::new();
    for row in position.pending.iter().filter(|row| row.on_a_new_site()) {
        let units = building.entry(row.process_id).or_default();
        *units = units
            .checked_add(row.units)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    if position
        .rooms
        .windows(2)
        .any(|pair| pair[0].process_id >= pair[1].process_id)
        || position.rooms.iter().any(|row| !built(row.process_id))
        || building
            .iter()
            .any(|(&process, &units)| units > whole(process))
    {
        return Err(MaterialCircuitError::EquipmentInvariant);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{equipment_site_installation_id, Room};
    use crate::{equipment_installation_id, ProcessId};

    #[test]
    fn a_machine_that_wears_out_is_replaced_while_a_site_is_built() {
        let room = Room {
            open: 100,
            building: 5,
        };
        // It wants 105: five on the site and the hundred beside them.
        assert_eq!(room.held_for(105), Ok(105));
        // It wants more: a new site for the rest.
        assert_eq!(room.held_for(150), Ok(150));
        // It wants only what stands: the five on the site do not stand in for those that wear out.
        assert_eq!(room.held_for(100), Ok(105));
        assert_eq!(room.held_for(90), Ok(95));
        assert_eq!(room.held_for(0), Ok(5));
    }

    #[test]
    fn only_the_machines_past_the_room_need_a_site() {
        let room = Room {
            open: 100,
            building: 0,
        };
        assert_eq!(room.past(98, 2), 0);
        assert_eq!(room.past(98, 7), 5);
        assert_eq!(room.past(100, 3), 3);
        // More stand than there is room for, as after a step to machines that do less each.
        assert_eq!(room.past(120, 3), 3);
    }

    #[test]
    fn a_site_and_what_fills_the_room_are_two_installations() {
        let process = ProcessId::from_bytes([3; 32]);
        assert_ne!(
            equipment_site_installation_id(4, process),
            equipment_installation_id(4, process)
        );
    }
}
