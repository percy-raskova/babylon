//! The county's government on the organizer's snapshot (ADR364; elections and government design
//! F.3 steps 6 and 14, G.3): the known-only page, read from the committed register under the
//! terms the campaign captured beside it.

use babylon_material_circuit::MaterialCatalog;
use babylon_practice_contract::CountyGovernmentTerms;
use babylon_tick::material_world::MaterialWorldRegister;

use super::OrganizerSnapshot;
use crate::national_economy::government;
use crate::runtime_session::RuntimeSessionErrorCode;

/// Put on `snapshot` the county's government as the organization knows it at `register`'s
/// close. A game without the Commission's `terms`, or a world without an organizer or a county
/// section, discloses none.
///
/// # Errors
///
/// `StorageRefused` for a register the page cannot be read from.
pub(crate) fn disclose_government(
    snapshot: &mut OrganizerSnapshot,
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    terms: Option<&CountyGovernmentTerms>,
) -> Result<(), RuntimeSessionErrorCode> {
    let (Some(terms), Some(reader)) = (terms, government::organization_reader(register)) else {
        snapshot.government = None;
        return Ok(());
    };
    snapshot.government = government::read_page(catalog, register, terms, &reader)
        .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
    Ok(())
}
