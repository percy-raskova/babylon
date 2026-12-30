//! What the households of a place keep over a period: their homes (ADR430) and the street economy of those who go
//! short (ADR490). The material base opens both, hands their books to the close and writes back what moved.

use crate::class_orientation::HomeStanding;
use crate::homes::Homes;
use crate::material_replay::MaterialBaseError;
use crate::material_staffing::{StaffingComposition, StaffingEffectContext};
use crate::material_world::{MaterialWorldRegister, PreparedMaterialWorld};
use crate::nation_jail::Jailing;
use crate::street::Street;
use babylon_bsl::causal_contract::AuditReceipt;
use babylon_graph::substrate::GraphSubstrate;
use babylon_material_circuit::{
    ClosedMaterialPeriod, FinalDemandPrincipalId, HomesBook, MaterialCatalog,
    MaterialCircuitTransition, StreetBook,
};
use babylon_practice_contract::OrganizerStreet;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialBaseError>;

/// The homes and the street economy of a period, each absent where the country has none.
pub(crate) struct Places {
    homes: Option<Homes>,
    street: Option<Street>,
    /// The street's sums, once the period closed.
    seen: Option<OrganizerStreet>,
}

impl Places {
    /// The homes with the landlords' decisions of last period, and the street with what its people lack and spend as
    /// the rules of last period left it. The close collects the rent and moves the street's money.
    ///
    /// # Errors
    /// A figure of either that the graph does not hold.
    pub(crate) fn open(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        catalog: &MaterialCatalog,
        opening: &MaterialWorldRegister,
    ) -> Result<Self> {
        Ok(Self {
            homes: Homes::open(graph, context, composition, opening)?,
            street: Street::open(graph, context, composition, catalog, opening.state())?,
            seen: None,
        })
    }

    /// The books the close works on.
    pub(crate) fn books(&self) -> (Option<&HomesBook>, Option<&StreetBook>) {
        (
            self.homes.as_ref().map(|homes| &homes.book),
            self.street.as_ref().map(|street| &street.book),
        )
    }

    /// Each account's people who come home from prison with their first record as the period closes (ADR495).
    pub(crate) fn new_records(&self) -> BTreeMap<FinalDemandPrincipalId, u64> {
        self.street
            .as_ref()
            .map(|street| street.new_records.clone())
            .unwrap_or_default()
    }

    /// What jail and prison did to each account, for its nations (ADR486).
    pub(crate) fn doors(&self) -> &[Jailing] {
        self.street.as_ref().map_or(&[], |street| &street.doors)
    }

    /// Take over the books as the close left them.
    pub(crate) fn follow(&mut self, closed: &ClosedMaterialPeriod) {
        if let Some((homes, after)) = self.homes.as_mut().zip(closed.homes()) {
            homes.book.clone_from(after);
        }
        if let Some((street, after)) = self.street.as_mut().zip(closed.street()) {
            street.book.clone_from(after);
        }
    }

    /// The law's steps at the period's end.
    ///
    /// # Errors
    /// As [`Homes::close`].
    pub(crate) fn close_homes(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<AuditReceipt>> {
        Ok(match &mut self.homes {
            Some(homes) => homes.close(graph, context, &transition.household_lifecycle)?,
            None => Vec::new(),
        })
    }

    /// What moved on the street, and what its rules read next.
    ///
    /// # Errors
    /// As [`Street::close`].
    pub(crate) fn close_street(
        &mut self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        composition: &StaffingComposition,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<AuditReceipt>> {
        let Some(street) = &self.street else {
            return Ok(Vec::new());
        };
        let (writes, seen) = street.close(graph, context, composition, transition)?;
        self.seen = Some(seen);
        Ok(writes)
    }

    /// Whom the labour market shuts out of the groups on the street, once the period's classes are read.
    ///
    /// # Errors
    /// As [`Street::count_shut_out`].
    pub(crate) fn count_shut_out(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
    ) -> Result<Vec<AuditReceipt>> {
        Ok(match &self.street {
            Some(street) => street.count_shut_out(graph, context)?,
            None => Vec::new(),
        })
    }

    /// How each group stands with its homes, for the class rules.
    ///
    /// # Errors
    /// As [`Homes::standings`].
    pub(crate) fn standings(&self) -> Result<BTreeMap<FinalDemandPrincipalId, HomeStanding>> {
        self.homes
            .as_ref()
            .map_or_else(|| Ok(BTreeMap::new()), Homes::standings)
            .map_err(Into::into)
    }

    /// Put what the organization can see of both in the closed world, and hand on the homes as the period closed.
    ///
    /// # Errors
    /// As [`Homes::disclose`].
    pub(crate) fn disclose(
        self,
        world: &mut PreparedMaterialWorld,
        opening: &MaterialWorldRegister,
    ) -> Result<Option<Homes>> {
        Homes::disclose(self.homes.as_ref(), opening, world)?;
        world.read_street(self.seen);
        Ok(self.homes)
    }
}
