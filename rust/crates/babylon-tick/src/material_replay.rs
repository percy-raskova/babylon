//! Explicit V3 successor owner for atomic graph and routed-material replay.
//!
//! Physical closing and admitted staffing join the detached graph transaction
//! before identity finalization. One acknowledgement publishes both owners.

#[path = "company_portfolio_bridge.rs"]
pub(crate) mod portfolios;
use crate::causal_events::ClosedPay;
use crate::class_orientation::{
    self, ClassOrientationError, HomeStanding, Movement, NationSides, OfferMade,
    OrientationReceipts,
};
use crate::class_reading::{self, ClassReadingError, ClassReceipts};
use crate::farmland::{self, Farmland, FarmlandError, Harvest};
use crate::food_stamps::{self, FoodStampsError};
use crate::homes::{Homes, HomesError};
use crate::labour_access::{self, Closed, Home, LabourAccess, LabourAccessError, RegionLife};
use crate::material_staffing::{
    MaterialStaffingError, StaffingComposition, StaffingEffectContext, StaffingEffects,
};
use crate::material_state::MaterialStateRows;
use crate::material_world::{
    ClassHoursRegister, CountyReviewRegister, EngagementOffer, MaterialWorldError,
    MaterialWorldRegister, PayFightAsks, PayFightRegister, PreparedMaterialWorld,
};
use crate::nations::{self, Nations, NationsClose, NationsError};
use crate::owners_council::{self, ForcePay};
use crate::places::Places;
use crate::prisons::{self, PrisonError};
use crate::public_venue::AdmittedPublicVenueSource;
use crate::replay_session::{
    IdentifiedTickReport, PreparedReplayCommitError, PreparedReplayTick, ReplayCommitDisposition,
    ReplayTickError, ReplayTickSession,
};
use crate::roster_graph::{self, RosterGraphError};
use crate::shared::Shared;
use crate::street::StreetError;
use crate::strike_reading::{self, HoursByHome, StrikeBooks, StrikeReadingError, StrikeRoom};
use crate::transfer::{self, TransferReading, TransferReceipts};
use crate::workplace_events::WorkplaceChanges;
use babylon_bsl::causal_contract::AuditReceipt;
use babylon_graph::stable_element::{MintedStems, StableElementResolver};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_practice_contract::CountyGovernmentTerms;
use babylon_practice_contract::EventError;
use babylon_practice_contract::PublicVenueHistory;
use babylon_practice_contract::StateForces;
use babylon_practice_contract::{EngagementInformant, EngagementSanctuary, OrganizerState};
use babylon_practice_contract::{FactionGround, FactionPlace};
pub use portfolios::CompanyGraphError;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::GraphSubstrate;
use babylon_graph::working_copy::DetachedCopy;

use babylon_kernel::replay::ReplaySeed;
use babylon_kernel::tick_content_hash::TickContentHash;

use crate::material_staffing;
use crate::material_world;
use babylon_bsl::causal_contract::ContractError;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AgencyAttendanceInput, AidResolveInput, AidTransport, CircuitAccounting, ClosedMaterialPeriod,
    CollectionResolveInput, CommonHarvestOrder, CompanyPortfolioSelection, FinalDemandPrincipalId,
    GoodId, GrantOpening, MaterialCatalog, MaterialCircuitError, MaterialCircuitTransition,
    OrderReceipt, OrganizationAccountId, PayStepReceipt, PeriodCloseInputs, PeriodOrderError,
    PeriodOrders, SetAsideClaim, SiteId, UnitId, WithheldReceipt,
};
use babylon_practice_contract::{
    CityPdRecordedOdds, OrderedPracticeActionBatch, OrganizerCommitment, PeriodEvents,
    PeriodEventsError,
};
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

const TICK_DOMAIN: &[u8] = b"babylon.material-tick-content.v3\0";
/// Exact fixed width of one canonical [`IdentifiedMaterialTick`] frame.
pub const TICK_IDENTITY_BYTES: usize = TICK_DOMAIN.len() + 12 + 7 * 32;

/// Typed refusal inside the detached material-base composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialBaseError {
    World(MaterialWorldError),
    Staffing(MaterialStaffingError),
    /// The class reading of ADR342 refused the period's receipts or its hypergraph.
    ClassReading(ClassReadingError),
    /// The class orientation of ledger 1.2 refused the period's receipts or its hypergraph.
    ClassOrientation(ClassOrientationError),
    /// The homes of the period (ADR430) do not add up, or the graph does not hold them whole.
    Homes(HomesError),
    /// The strike ledger disagrees with the receipts or cannot hold the strike.
    Strikes(StrikeReadingError),
    /// Only the material close can make, update or cut a strike.
    StrikeOwner {
        rule_id: String,
    },
    /// The nations of the period (ADR480) do not add up, or the graph does not hold them whole.
    Nations(NationsError),
    Street(StreetError),
    Company(CompanyGraphError),
    /// The close's staffing could not be read for the workplaces it closed (ADR420).
    Workplaces(EventError),
    /// The regions abroad and their lanes (ADR392).
    LabourAccess(LabourAccessError),
    Farmland(FarmlandError),
    /// What a household needs, or the food stamps it is owed, did not cross the period boundary (ADR404).
    FoodStamps(Box<FoodStampsError>),
    /// A BSL rule other than `vitality/food-stamps` could write who is owed them, or any rule the evidence.
    FoodStampsFieldOwner {
        rule_id: String,
        field: String,
    },
    /// The jails and prisons (ADR450).
    Prisons(PrisonError),
    /// The organization's roster on its node and its members' workplaces (ADR423).
    Roster(RosterGraphError),
    CompanyFieldOwner {
        rule_id: String,
        field: String,
    },
    /// A BSL rule could overwrite a graph field owned by native staffing.
    StaffingFieldOwner {
        rule_id: String,
        field: String,
    },
    /// A BSL rule could take out of the graph what the engine opened and still reads (ADR423): no rule brings in a node
    /// of this type, so none may remove one.
    OpeningElementRemoval {
        rule_id: String,
        node_type: String,
    },
    /// The existing bounded effect analyzer refused the retained rule AST.
    StaffingEffectAnalysis {
        rule_id: String,
        error: ContractError,
    },
    Period,
    /// The orders of the period were refused by the close (ADR323), or given to a catalog whose people do not
    /// look for work in their place.
    Order(PeriodOrderError),
    MissingCandidate,
    /// Accepted gift did not match its captured material mandate exactly.
    AidMandateMismatch,
    MissingResolver,
    /// A material session must bind exactly one authored whole-period operation.
    InvocationCount {
        found: usize,
    },
}
impl std::fmt::Display for MaterialBaseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "material-base composition refused: {self:?}")
    }
}
impl std::error::Error for MaterialBaseError {}
impl From<MaterialWorldError> for MaterialBaseError {
    fn from(error: MaterialWorldError) -> Self {
        Self::World(error)
    }
}
impl From<FarmlandError> for MaterialBaseError {
    fn from(error: FarmlandError) -> Self {
        Self::Farmland(error)
    }
}
impl From<MaterialCircuitError> for MaterialBaseError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::World(error.into())
    }
}
impl From<FoodStampsError> for MaterialBaseError {
    fn from(error: FoodStampsError) -> Self {
        Self::FoodStamps(Box::new(error))
    }
}
impl From<PrisonError> for MaterialBaseError {
    fn from(error: PrisonError) -> Self {
        Self::Prisons(error)
    }
}
impl From<MaterialStaffingError> for MaterialBaseError {
    fn from(error: MaterialStaffingError) -> Self {
        Self::Staffing(error)
    }
}

impl From<NationsError> for MaterialBaseError {
    fn from(error: NationsError) -> Self {
        Self::Nations(error)
    }
}

impl From<StreetError> for MaterialBaseError {
    fn from(error: StreetError) -> Self {
        Self::Street(error)
    }
}
impl From<HomesError> for MaterialBaseError {
    fn from(error: HomesError) -> Self {
        Self::Homes(error)
    }
}
impl From<EventError> for MaterialBaseError {
    fn from(error: EventError) -> Self {
        Self::Workplaces(error)
    }
}
impl From<LabourAccessError> for MaterialBaseError {
    fn from(error: LabourAccessError) -> Self {
        Self::LabourAccess(error)
    }
}

pub(crate) struct MaterialBaseClose {
    pub(crate) world: PreparedMaterialWorld,
    pub(crate) staffing: StaffingEffects,
    pub(crate) company_writes: Vec<AuditReceipt>,
    pub(crate) region_writes: Vec<AuditReceipt>,
    pub(crate) land_writes: Vec<AuditReceipt>,
    /// The writes of what each household needs and has; empty unless the graph has food stamps (ADR404).
    pub(crate) need_writes: Vec<AuditReceipt>,
    /// The writes on the jails and prisons; empty unless the graph has them (ADR450).
    pub(crate) prison_writes: Vec<AuditReceipt>,
    /// The roster's counts as the period opened; empty in a world that keeps no locals.
    pub(crate) roster_writes: Vec<AuditReceipt>,
    /// The class reading's audit receipts and the homes'; empty unless the graph carries either layer.
    pub(crate) class_writes: Vec<AuditReceipt>,
    /// The household pools with persons at the revolutionary corner this period (ADR368); empty
    /// unless the graph carries the class layer.
    pub(crate) sanctuary: Vec<EngagementSanctuary>,
    /// The household pools with persons who would inform for City PD this period (ADR369); empty
    /// unless the graph carries the class layer.
    pub(crate) informants: Vec<EngagementInformant>,
    /// The new names after adding or retiring strikes. None when only their fields changed.
    pub(crate) strikes: Option<MintedStems>,
    /// The county's homes as the period closed, where the graph holds any.
    pub(crate) homes: Option<Homes>,
    /// The county as its faction finds it (ADR481); no workplace unless the graph counts nations.
    pub(crate) ground: FactionGround,
}

pub(crate) struct MaterialBaseInputs<'a> {
    pub(crate) catalog: &'a MaterialCatalog,
    pub(crate) opening: &'a MaterialWorldRegister,
    pub(crate) labor: &'a StaffingComposition,
    pub(crate) commitment: Option<&'a OrganizerCommitment>,
    pub(crate) venue_sources: &'a [AdmittedPublicVenueSource],
    /// The state and federal forces the campaign carries (ADR347 E.2).
    pub(crate) forces: &'a StateForces,
    /// The orders of the period (ADR323), when it has any; the register stores what they did.
    pub(crate) orders: Option<&'a PeriodOrders>,
    /// The county's government terms the campaign captured (ADR364), when it has the Commission.
    pub(crate) county_government: Option<&'a CountyGovernmentTerms>,
    /// City PD's recorded model odds for this period (Amendment AN), when the host asked.
    pub(crate) city_pd_odds: Option<&'a CityPdRecordedOdds>,
    /// The good that is food; only a graph with food stamps reads it (ADR404).
    pub(crate) food: Option<GoodId>,
    /// Immutable grant origins and resident bindings from the admitted campaign.
    pub(crate) grant_opening: Option<&'a GrantOpening>,
}
impl MaterialBaseInputs<'_> {
    fn agency_inputs(
        &self,
        resolver: &StableElementResolver,
    ) -> Result<Vec<AgencyAttendanceInput>, MaterialBaseError> {
        let Some(pd) = self.opening.city_pd() else {
            return Ok(Vec::new());
        };
        pd.validate(
            self.catalog,
            self.opening.state(),
            self.opening.completed_tick(),
            resolver,
        )
        .map_err(|error| MaterialBaseError::World(MaterialWorldError::CityPd(error)))?;
        let decision = pd
            .state
            .last_decision
            .as_ref()
            .ok_or(MaterialWorldError::Wire)?;
        let babylon_practice_contract::CityPdDecision::Selected(intent) = &decision.decision else {
            return Ok(Vec::new());
        };
        if intent.source_period != self.opening.completed_tick()
            || intent.resolve_period != self.opening.state().period
        {
            return Err(MaterialWorldError::PeriodMismatch.into());
        }
        let principal =
            FinalDemandPrincipalId::from_bytes(pd.config.investigator_household_account_id);
        let residence = self
            .opening
            .state()
            .final_demand_principals
            .iter()
            .find(|row| row.id == principal)
            .ok_or(MaterialWorldError::Wire)?
            .location;
        Ok(vec![AgencyAttendanceInput {
            intent_id: intent.intent_id,
            shift_id: babylon_material_circuit::agency_shift_id(
                intent.resolve_period,
                intent.intent_id,
            ),
            agency: OrganizationAccountId::from_bytes(pd.config.agency_account_id),
            principal_id: principal,
            residence,
            labor_unit_id: UnitId::from_bytes(pd.config.labor_unit_id),
            due_period: intent.resolve_period,
            hours: pd.config.visit_hours,
            hourly_rate: Currency::from_micro_units(pd.config.hourly_wage_micros),
        }])
    }
    pub(crate) fn validate_actions(
        &self,
        actions: &OrderedPracticeActionBatch,
    ) -> Result<bool, MaterialBaseError> {
        match (
            self.opening.organizer_config(),
            self.opening.organizer_state(),
        ) {
            (Some(config), Some(state)) => {
                let expected = babylon_practice_contract::organizer_action_batch(
                    config,
                    state,
                    self.commitment,
                    actions.session().clone(),
                )
                .map_err(|error| MaterialBaseError::World(error.into()))?;
                if expected.canonical_bytes() != actions.canonical_bytes() {
                    return Err(MaterialBaseError::World(MaterialWorldError::Wire));
                }
                Ok(true)
            }
            (None, None) if self.commitment.is_none() => Ok(false),
            _ => Err(MaterialBaseError::World(MaterialWorldError::Wire)),
        }
    }
    fn aid_inputs(&self) -> Result<Vec<AidResolveInput>, MaterialBaseError> {
        use babylon_practice_contract::{OrganizerAidKind, OrganizerAllocation, OrganizerChoice};
        let Some(accepted) = self.commitment else {
            return Ok(Vec::new());
        };
        if !matches!(
            accepted.command.choice,
            OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
        ) {
            return Ok(Vec::new());
        }
        let config = self
            .opening
            .organizer_config()
            .ok_or(MaterialWorldError::Wire)?;
        let opening = self
            .opening
            .organizer_state()
            .ok_or(MaterialWorldError::Wire)?;
        let gift = babylon_practice_contract::organizer_aid_commitment(config, opening, accepted)
            .map_err(|error| MaterialBaseError::World(error.into()))?;
        let CircuitAccounting::Monetary(_) = &self.opening.state().accounting else {
            return Err(MaterialWorldError::Wire.into());
        };
        let mut matches = self
            .catalog
            .aid_mandates
            .iter()
            .filter(|row| row.id == gift.mandate_id);
        let mandate = matches
            .next()
            .ok_or(MaterialBaseError::AidMandateMismatch)?;
        if matches.next().is_some()
            || mandate.source_hash != gift.source_hash
            || mandate.donor_actor != gift.donor_actor_id
            || mandate.recipient_actor != gift.recipient_actor_id
            || mandate.donor_contributor_id != gift.donor_contributor_id
            || mandate.donor.as_bytes() != gift.donor_principal_id
            || mandate.recipient.as_bytes() != gift.recipient_principal_id
            || !matches!(
                (gift.kind, mandate.transport),
                (OrganizerAidKind::Local, AidTransport::Local)
                    | (OrganizerAidKind::Remote, AidTransport::Routed { .. })
            )
            || accepted.command.expected_period != self.opening.completed_tick()
            || accepted.resolves_period != self.opening.state().period
        {
            return Err(MaterialBaseError::AidMandateMismatch);
        }
        let binding = config
            .aid_bindings
            .iter()
            .find(|row| row.kind == gift.kind)
            .ok_or(MaterialBaseError::AidMandateMismatch)?;
        let OrganizerAllocation::Aid {
            food_quantity,
            cash_micros,
        } = accepted.command.allocation
        else {
            return Err(MaterialBaseError::AidMandateMismatch);
        };
        if binding.maximum_food_quantity != mandate.maximum_quantity
            || binding.maximum_cash_micros != mandate.maximum_cash.micro_units()
            || binding.initial_food_quantity != mandate.initial_quantity
            || binding.initial_cash_micros != mandate.initial_cash.micro_units()
            || matches!(
                binding.receiving_consent,
                babylon_practice_contract::OrganizerGiftConsent::Accept
            ) != matches!(
                mandate.food_receiving,
                babylon_material_circuit::AidReceiving::Accept
            )
            || matches!(
                binding.cash_receiving_consent,
                babylon_practice_contract::OrganizerGiftConsent::Accept
            ) != matches!(
                mandate.cash_receiving,
                babylon_material_circuit::AidReceiving::Accept
            )
        {
            return Err(MaterialBaseError::AidMandateMismatch);
        }
        Ok(vec![AidResolveInput {
            mandate_id: mandate.id,
            source_hash: mandate.source_hash,
            admitted_period: accepted.command.expected_period,
            donor_actor: gift.donor_actor_id,
            recipient_actor: gift.recipient_actor_id,
            quantity: food_quantity,
            cash: babylon_kernel::currency::Currency::from_micro_units(cash_micros),
        }])
    }
    /// The close. A catalog whose people look for work in their place closes with what the stop rule
    /// remembers of each workplace, read from the graph (PER-371); any other closes as it always has.
    fn close(
        &self,
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        inputs: PeriodCloseInputs<'_>,
        orders: Option<&PeriodOrders>,
    ) -> Result<ClosedMaterialPeriod, MaterialBaseError> {
        // The opening register admitted its state when it was built or read, and the period seals its own once the
        // city, the county and the organizer have written theirs. So the close itself checks neither.
        if self.catalog.seeks_in_place() != self.labor.seeks_in_place() {
            return Err(MaterialStaffingError::NodeBinding.into());
        }
        if !self.catalog.seeks_in_place() {
            // The orders of a period are carried only where people look for work in their place (the country).
            if orders.is_some() {
                return Err(MaterialBaseError::Order(
                    PeriodOrderError::StaffingWithoutSeekers,
                ));
            }
            // Keep the portfolio close's inputs in worlds without workplace search.
            let support = PeriodCloseInputs {
                aid: inputs.aid,
                collections: inputs.collections,
                agency: inputs.agency,
                previous: inputs.previous,
                selections: inputs.selections,
                grant_opening: inputs.grant_opening,
                opening_admitted: true,
                admitted_after: true,
                ..PeriodCloseInputs::none()
            };
            return Ok(babylon_material_circuit::close_material_period_with_inputs(
                self.catalog,
                self.opening.state(),
                &support,
            )?);
        }
        let standing = material_staffing::read_standing(graph, context, self.labor)?;
        let inputs = PeriodCloseInputs {
            standing: Some(&standing),
            opening_admitted: true,
            admitted_after: true,
            ..inputs
        };
        match orders {
            None => Ok(babylon_material_circuit::close_material_period_with_inputs(
                self.catalog,
                self.opening.state(),
                &inputs,
            )?),
            Some(orders) => babylon_material_circuit::close_material_period_with_ordered_inputs(
                self.catalog,
                self.opening.state(),
                &inputs,
                orders,
            )
            .map_err(|error| match error {
                babylon_material_circuit::OrderedCloseError::Order(order) => {
                    MaterialBaseError::Order(order)
                }
                babylon_material_circuit::OrderedCloseError::Circuit(circuit) => circuit.into(),
            }),
        }
    }

    /// The staffed period, with its members at work and those who left the workforce on its transition.
    fn staff(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        closed: ClosedMaterialPeriod,
        nations: Option<&mut Nations>,
    ) -> Result<
        (
            StaffingEffects,
            MaterialCircuitTransition,
            Vec<PayStepReceipt>,
        ),
        MaterialBaseError,
    > {
        let (effects, mut transition, pay_steps) =
            self.staff_pools(graph, context, closed, nations)?;
        transition.staffing_members = effects.member_receipts().to_vec();
        transition
            .resident_workforce_attrition
            .clone_from(&effects.attrition);
        Ok((effects, transition, pay_steps))
    }

    /// The staffing and the finish of a closed period, and the steps of pay its employers took: by place for a
    /// catalog that seeks in place, else pool by pool, where no employer moves its pay.
    fn staff_pools(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        closed: ClosedMaterialPeriod,
        nations: Option<&mut Nations>,
    ) -> Result<
        (
            StaffingEffects,
            MaterialCircuitTransition,
            Vec<PayStepReceipt>,
        ),
        MaterialBaseError,
    > {
        if self.catalog.seeks_in_place() {
            // The workplaces a contract of the organization covers at this close: their employers do not cut (PF11).
            let contracted = self.opening.contract_dates(self.commitment).no_cut;
            let (effects, placed) = material_staffing::apply_place_staffing(
                graph,
                context,
                self.labor,
                self.catalog,
                &closed,
                &contracted,
                nations.map(Nations::work),
            )?;
            let transition = closed.finish_with_place_staffing(self.catalog, &placed)?;
            return Ok((effects, transition, placed.pay_steps().to_vec()));
        }
        let bindings = self
            .labor
            .bindings()
            .iter()
            .map(|row| row.pool().clone())
            .collect::<Vec<_>>();
        let requests = closed.staffing_requests(self.catalog, &bindings)?;
        let effects = material_staffing::apply_material_staffing(
            graph,
            context,
            self.labor,
            closed.closing_period(),
            &requests,
            closed.household_lifecycle(),
            &closed.jail(),
        )?;
        let transition = closed.finish_with_workforce(
            self.catalog,
            effects.next_labor().to_vec(),
            effects.next_member_labor().to_vec(),
        )?;
        Ok((effects, transition, Vec::new()))
    }

    /// Each company's choice among its portfolios, read from the completed graph.
    fn selections(
        &self,
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
    ) -> Result<Vec<CompanyPortfolioSelection>, MaterialBaseError> {
        self.opening
            .company_portfolios()
            .map(|register| portfolios::selections(graph, context, register))
            .transpose()
            .map(Option::unwrap_or_default)
            .map_err(MaterialBaseError::Company)
    }

    /// The voluntary collections the organizer's accepted order asks for; none without an organizer.
    fn collection_inputs(&self) -> Result<Vec<CollectionResolveInput>, MaterialBaseError> {
        match (
            self.opening.organizer_config(),
            self.opening.organizer_state(),
        ) {
            (Some(config), Some(organizer)) => {
                Ok(crate::material_world::organizer_collection::input(
                    self.catalog,
                    config,
                    organizer,
                    self.commitment,
                    self.opening.state(),
                )?)
            }
            (None, None) if self.commitment.is_none() => Ok(vec![]),
            _ => Err(MaterialWorldError::Wire.into()),
        }
    }

    /// The homes and the nations after the period. The law's steps move before the classes are read: a household put
    /// out of its home goes without. The nations' counts move with the people, with what they did and what the settler
    /// program took and paid.
    fn close_layers(
        &self,
        (places, nations): (&mut Places, &mut Option<Nations>),
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<AuditReceipt>, MaterialBaseError> {
        let mut writes = places.close_homes(graph, context, transition)?;
        let Some(nations) = nations else {
            return Ok(writes);
        };
        let hours = nations::hours_against(
            self.opening.organizer_state(),
            self.opening.organizer_journal(),
            transition,
        );
        let rent = labour_access::stored_rent(graph)?;
        let lost_rent = labour_access::lost_rent(graph)?;
        writes.extend(nations.close(
            graph,
            context,
            NationsClose {
                period: self.opening.completed_tick() + 1,
                transition,
                hours: &hours,
                rent,
                lost_rent,
                force_hours: self.force_pay().map_or(0, |force| force.hours),
            },
        )?);
        Ok(writes)
    }

    /// The pay of the county's police, where the campaign has City PD.
    fn force_pay(&self) -> Option<ForcePay> {
        let pd = &self.opening.city_pd()?.config;
        let hours = pd.payroll_positions * pd.payroll_hours_per_position;
        Some(ForcePay {
            site: SiteId::from_bytes(pd.payroll_site_account_id),
            micros: pd.payroll_micros,
            hours,
        })
    }

    /// The nations as the period opens: whom the settler program takes from and pays, by the counts and the cut of last
    /// period (ADR480), and the contracts the county buys the owners' council off with, out of its police's pay (ADR484).
    fn open_nations(
        &self,
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
    ) -> Result<(Option<Nations>, Option<SetAsideClaim>), MaterialBaseError> {
        let remembered = self.opening.class_hours().map(|memory| &memory.work);
        let owners = owners_council::owners(self.opening.state());
        let nations = Nations::open(graph, context, self.labor, remembered, owners)?;
        let contracts = match nations.as_ref().zip(self.force_pay()) {
            Some((nations, force)) => nations.contracts(force)?,
            None => None,
        };
        Ok((nations, contracts))
    }

    /// What the movement fielded in the closed period, where the campaign has one.
    fn movement(&self, transition: &MaterialCircuitTransition) -> Option<Movement> {
        Movement::read(
            self.opening.organizer_state()?,
            self.opening.organizer_journal(),
            self.opening.city_pd(),
            self.forces,
            &withheld_of(transition),
        )
    }

    /// The hours the organization's members gave to common land in its last resolved period, and its county (ADR441).
    fn tended(&self) -> Option<(EconomicLocation, u64)> {
        let hours = self.opening.organizer_journal()?.common_land_hours();
        Some((self.opening.organized_county()?, hours)).filter(|(_, hours)| *hours > 0)
    }

    /// The care that the members' hours of the last resolved period come to, for the people of the organization's
    /// county; none where they gave none.
    fn care(&self) -> Option<CommonHarvestOrder> {
        let hours = self.opening.organizer_journal()?.care_hours();
        let care = self.opening.organizer_config()?.organization?.care?;
        let quantity = care.units_in(hours).filter(|units| *units > 0)?;
        Some(CommonHarvestOrder {
            location: self.opening.organized_county()?,
            good_id: GoodId::from_bytes(care.good_id),
            unit_id: UnitId::from_bytes(care.unit_id),
            quantity,
            hours,
        })
    }

    /// The orders of the period with what the members' programs give: the food that common land grew (ADR441) and care.
    fn orders_with_programs(&self, farmland: &Farmland) -> Option<Cow<'_, PeriodOrders>> {
        let orders = self.orders.map(Cow::Borrowed);
        let harvest = self
            .opening
            .organized_county()
            .and_then(|county| farmland.common_harvest(self.catalog, county));
        let mut given: Vec<_> = harvest.into_iter().chain(self.care()).collect();
        if given.is_empty() {
            return orders;
        }
        given.sort_by_key(|row| (row.location, row.good_id, row.unit_id));
        let mut orders = orders.map_or_else(
            || PeriodOrders::none(self.opening.state().period),
            Cow::into_owned,
        );
        orders.common_harvests = given;
        Some(Cow::Owned(orders))
    }

    /// Write what the farms of each place made in the closed period onto its land (ADR440).
    fn record_harvests(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        farmland: &Farmland,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<AuditReceipt>, FarmlandError> {
        let period = self.opening.completed_tick() + 1;
        let harvests = Harvest::read(
            farmland,
            self.labor,
            self.catalog,
            transition,
            period,
            self.tended(),
        )?;
        farmland::publish(graph, context, farmland, &harvests)
    }

    /// Refuses a period other than the next, and an opening whose labor the graph does not hold.
    fn admit(
        &self,
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        tick: i64,
    ) -> Result<(), MaterialBaseError> {
        if u64::try_from(tick).ok() != self.opening.completed_tick().checked_add(1) {
            return Err(MaterialBaseError::Period);
        }
        let opening = self.opening.state();
        material_staffing::validate_opening_labor(graph, context, self.labor, opening)?;
        Ok(())
    }

    /// Prepare the closed world and record the landlords that households can see at this close.
    fn prepare_world(
        &self,
        transition: MaterialCircuitTransition,
        orders: Option<&PeriodOrders>,
        class_hours: Option<ClassHoursRegister>,
    ) -> Result<PreparedMaterialWorld, MaterialWorldError> {
        self.opening.prepare_transition(
            self.catalog,
            transition,
            self.commitment,
            self.venue_sources,
            self.forces,
            orders,
            class_hours,
        )
    }

    /// The classes as the period closes, with what stands around them.
    fn classes(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        transition: &MaterialCircuitTransition,
        access: &LabourAccess,
        movement: Option<&Movement>,
        (homes, offer): (
            &BTreeMap<FinalDemandPrincipalId, HomeStanding>,
            Option<&OfferMade>,
        ),
    ) -> Result<ClassReadingClose, MaterialBaseError> {
        read_classes(
            graph,
            context,
            self.labor,
            self.catalog,
            self.opening,
            transition,
            Around {
                movement,
                homes,
                access,
                offer,
            },
        )
    }

    /// What the households needed and could pay for as the period closed, and what those who went short did on the
    /// street, for the rules of the next.
    fn close_needs(
        &self,
        places: &mut Places,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<AuditReceipt>, MaterialBaseError> {
        let mut writes = food_stamps::publish(
            graph,
            context,
            self.labor,
            self.catalog,
            transition,
            self.food,
        )?;
        writes.extend(places.close_street(graph, context, self.labor, transition)?);
        Ok(writes)
    }

    pub(crate) fn prepare(
        self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        strike_room: Option<StrikeRoom>,
        tick: i64,
    ) -> Result<MaterialBaseClose, MaterialBaseError> {
        self.admit(graph, context, tick)?;
        let composition = self.labor;
        let aid_inputs = self.aid_inputs()?;
        let agency_inputs = self.agency_inputs(context.resolver)?;
        let collection_inputs = self.collection_inputs()?;
        let selections = self.selections(graph, context)?;
        // The homes and the street economy as the rules of last period left them (ADR430, ADR490).
        let mut places = Places::open(graph, context, composition, self.catalog, self.opening)?;
        let (mut nations, contracts) = self.open_nations(graph, context)?;
        if let Some(nations) = &mut nations {
            nations.work().come_home(places.new_records());
            nations.jail(places.doors())?;
        }
        let (homes, street) = places.books();
        let access = labour_access::read(graph, context, self.catalog)?;
        let farmland = farmland::read(graph, context, composition, self.catalog)?;
        let orders = self.orders_with_programs(&farmland);
        let food_aid = food_stamps::claims(graph, context, composition, self.opening.state())?;
        let closed = self.close(
            &*graph,
            context,
            PeriodCloseInputs {
                aid: &aid_inputs,
                collections: &collection_inputs,
                agency: &agency_inputs,
                previous: self.opening.company_portfolios(),
                selections: &selections,
                homes,
                street,
                standing: None,
                limits: access.limits(),
                grounds: farmland.grounds(),
                kept_at: access.kept_at(),
                food_aid: &food_aid,
                grant_opening: self.grant_opening,
                preference: nations.as_ref().map_or(&[], Nations::claims),
                set_aside: contracts.as_ref(),
                ..PeriodCloseInputs::none()
            },
            orders.as_deref(),
        )?;
        places.follow(&closed);
        let shipped = labour_access::shipped(&access, self.opening.state(), &closed)?;
        let (effects, transition, pay_steps) =
            self.staff(graph, context, closed, nations.as_mut())?;
        let layer_writes =
            self.close_layers((&mut places, &mut nations), graph, context, &transition)?;
        let need_writes = self.close_needs(&mut places, graph, context, &transition)?;
        // After payments and staffing close, the period's relations are read into the
        // class hypergraph (ADR342). Regions also use the transfer without a class layer.
        let home = Home::read(&access, self.opening.state(), &transition)?;
        let homes = places.standings()?;
        let movement = self.movement(&transition);
        let offer = self.offer(nations.as_ref(), &transition)?;
        let (mut class_writes, mut class_hours, sanctuary, informants, transfer, landings, sides) =
            self.classes(
                graph,
                context,
                &transition,
                &access,
                movement.as_ref(),
                (&homes, offer.as_ref()),
            )?;
        class_writes.extend(layer_writes);
        class_writes.extend(follow_classes(
            graph,
            context,
            class_hours.as_mut(),
            nations.as_mut(),
            (&homes, &sides),
        )?);
        class_writes.extend(places.count_shut_out(graph, context)?);
        let strikes =
            self.read_strikes(graph, context, strike_room, &transition, &mut class_writes)?;
        let lives = RegionLife::read(&access, self.opening.state(), &transition, &transfer)?;
        let prison_writes = prisons::publish(graph, context, self.opening, &transition)?;
        let land_writes = self.record_harvests(graph, context, &farmland, &transition)?;
        let workplaces = WorkplaceChanges::read(self.catalog, self.opening.state(), &transition)?;
        let mut world = self.prepare_world(transition, orders.as_deref(), class_hours)?;
        let homes = places.disclose(&mut world, self.opening)?;
        let company_writes = publish_companies(graph, context, self.catalog, world.register())?;
        let region_writes =
            publish_regions(graph, context, &access, (&shipped, &lives, home), &world)?;
        let roster_writes =
            publish_roster(graph, context, composition, self.opening, movement.as_ref())?;
        Ok(MaterialBaseClose {
            world: world
                .with_pay_steps(pay_steps)
                .with_workplace_changes(workplaces),
            staffing: effects,
            company_writes,
            region_writes,
            land_writes,
            need_writes,
            prison_writes,
            roster_writes,
            class_writes,
            sanctuary,
            informants,
            strikes,
            homes,
            ground: OfferMade::ground(offer.as_ref(), landings),
        })
    }

    /// Publish the strike from the closed period, with the ending read from its opening book.
    fn read_strikes(
        &self,
        graph: &mut impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        room: Option<StrikeRoom>,
        transition: &MaterialCircuitTransition,
        writes: &mut Vec<AuditReceipt>,
    ) -> Result<Option<MintedStems>, MaterialBaseError> {
        let Some(room) = room else {
            return Ok(None);
        };
        let period = self.opening.completed_tick().saturating_add(1);
        let books = StrikeBooks {
            period,
            withheld: &withheld_of(transition),
            ended: &|site| strike_reading::how_it_ended(self.opening, site, period),
            called: &|site| strike_reading::first_called(self.opening, site),
            worked: &|site| worked_at(transition, site),
            helped: &|site| strike_reading::helped(self.opening, site),
        };
        let (receipts, shape) =
            strike_reading::apply_strike_reading(graph, context, self.labor, Some(room), books)
                .map_err(MaterialBaseError::Strikes)?
                .into_parts();
        writes.extend(receipts);
        Ok(shape)
    }

    /// What the settler program offers a person, against a member's dues, where nations are counted (ADR481).
    fn offer(
        &self,
        nations: Option<&Nations>,
        transition: &MaterialCircuitTransition,
    ) -> Result<Option<OfferMade>, MaterialBaseError> {
        let dues = self
            .opening
            .organizer_config()
            .and_then(|config| config.dues)
            .map_or(0, |dues| dues.share_bps);
        let mut offer = nations
            .map(|nations| nations.offer(transition, dues))
            .transpose()?;
        if let Some(offer) = &mut offer {
            offer.police = self
                .opening
                .city_pd()
                .map(|pd| SiteId::from_bytes(pd.config.payroll_site_account_id));
        }
        Ok(offer)
    }
}

/// Write what each company's script reads of the closed period. A world without companies writes nothing.
fn publish_companies(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    catalog: &MaterialCatalog,
    closed: &MaterialWorldRegister,
) -> Result<Vec<AuditReceipt>, MaterialBaseError> {
    closed
        .company_portfolios()
        .zip(catalog.company_portfolios)
        .map_or(Ok(Vec::new()), |(register, policy)| {
            portfolios::publish(graph, context, policy, register)
        })
        .map_err(MaterialBaseError::Company)
}

/// Write what the organization's roster and its fight with the forces were as the period opened. A world with no
/// organization book writes nothing.
fn publish_roster(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    opening: &MaterialWorldRegister,
    movement: Option<&Movement>,
) -> Result<Vec<AuditReceipt>, MaterialBaseError> {
    opening
        .organizer_config()
        .zip(opening.organizer_state())
        .zip(movement)
        .map_or(Ok(Vec::new()), |(organizer, movement)| {
            roster_graph::publish(graph, context, composition, organizer, movement)
        })
        .map_err(MaterialBaseError::Roster)
}

/// Writes what the closed period left on the regions' and the country's nodes: what each region sent, how its people
/// lived, and life at home.
fn publish_regions(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    access: &LabourAccess,
    (shipped, lives, home): (&[u64], &[RegionLife], Home),
    world: &PreparedMaterialWorld,
) -> Result<Vec<AuditReceipt>, MaterialBaseError> {
    let closed = Closed {
        shipped,
        lives,
        home,
    };
    let period = world.register().completed_tick();
    Ok(labour_access::publish(
        graph, context, access, &closed, period,
    )?)
}

/// The hours withheld by order in one closed period (ADR323), in member order.
/// The hours each group attended at `site`.
fn worked_at(transition: &MaterialCircuitTransition, site: SiteId) -> HoursByHome {
    let mut worked = HoursByHome::new();
    for row in &transition.member_labor_use {
        if row.site_id == site && row.attended_hours > 0 {
            let hours = worked.entry(row.payee).or_default();
            *hours = hours.saturating_add(row.attended_hours);
        }
    }
    worked
}

fn withheld_of(transition: &MaterialCircuitTransition) -> Vec<WithheldReceipt> {
    transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::Withheld(withheld) => Some(*withheld),
            _ => None,
        })
        .collect()
}

/// The class reading leaves audit receipts, the memory of meetings, household pools standing
/// with the movement (ADR368), those who would inform (ADR369) and the transfer reading.
type ClassReadingClose = (
    Vec<AuditReceipt>,
    Option<ClassHoursRegister>,
    Vec<EngagementSanctuary>,
    Vec<EngagementInformant>,
    TransferReading,
    Vec<FactionPlace>,
    NationSides,
);

/// What stands around the classes as the period closes.
#[derive(Clone, Copy)]
struct Around<'a> {
    movement: Option<&'a Movement>,
    /// How each household group stands with its homes.
    homes: &'a BTreeMap<FinalDemandPrincipalId, HomeStanding>,
    /// The regions that need a reading and the lanes they have closed.
    access: &'a LabourAccess,
    /// The settler program's offer, where nations are counted.
    offer: Option<&'a OfferMade>,
}

/// The household needs that no market orders by price: what only the State's offices provide.
fn public_offices(catalog: &MaterialCatalog) -> BTreeSet<(GoodId, UnitId)> {
    let Some(policy) = &catalog.market_clearing else {
        return BTreeSet::new();
    };
    catalog
        .household_needs
        .iter()
        .map(|need| (need.good_id, need.unit_id))
        .filter(|need| !policy.paying_order.contains(need))
        .collect()
}

/// The class reading of one closed period, read from the transition's receipts, and how each household group leans
/// after it, read with what the class layer remembers. Returns the audit receipts of both and the memory as the period
/// closed.
fn read_classes(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    catalog: &MaterialCatalog,
    opening: &MaterialWorldRegister,
    transition: &MaterialCircuitTransition,
    around: Around<'_>,
) -> Result<ClassReadingClose, MaterialBaseError> {
    let refused = |error| MaterialBaseError::ClassReading(error);
    let ledger = opening.class_hours();
    if class_reading::has_class_layer(graph) != ledger.is_some() {
        return Err(refused(ClassReadingError::Ledger));
    }
    // Both class orientation and the politics of a region need the hours given and returned.
    // Read the transfer once, even when a scenario carries just one of the two layers.
    let reading = if ledger.is_some() || around.access.has_regions() {
        transfer::read(
            &TransferReceipts {
                labor_use: &transition.member_labor_use,
                wages: &transition.wage_accruals,
                household_time: &transition.household_time,
                staffing: &transition.staffing_members,
                households: &transition.household_lifecycle,
                broken_away: &around.access.broken_away(opening.state()),
            },
            &catalog.trades,
        )
        .map_err(|error| refused(ClassReadingError::Transfer(error)))?
    } else {
        TransferReading::default()
    };
    let Some(ledger) = ledger else {
        return Ok((
            Vec::new(),
            None,
            Vec::new(),
            Vec::new(),
            reading,
            Vec::new(),
            NationSides::new(),
        ));
    };
    let read = class_reading::apply_class_reading(
        graph,
        context,
        composition,
        ClassReceipts {
            staffing_members: &transition.staffing_members,
            member_labor_use: &transition.member_labor_use,
            wage_accruals: &transition.wage_accruals,
            company_distributions: &transition.company_distributions,
            public_budgets: &transition.public_budgets,
            adjustments: &transition.adjustments,
            household_lifecycle: &transition.household_lifecycle,
            transfer: &reading,
        },
    )
    .map_err(refused)?;
    let harvests = babylon_material_circuit::common_harvests_of(&transition.orders);
    let mut memory = ledger.clone();
    // Where each household survives, read from the same period after its classes (ledger 1.2).
    let oriented = class_orientation::apply_class_orientation(
        graph,
        context,
        composition,
        OrientationReceipts {
            stakes: read.stakes(),
            consumption: &transition.household_consumption,
            services: &transition.household_services,
            demand: &transition.household_demand,
            markets: &transition.market_clearings,
            tiers: &transition.household_tiers,
            programs: &transition.public_programs,
            harvests: &harvests,
            public_offices: &public_offices(catalog),
            labor_use: &transition.member_labor_use,
            movement: around.movement,
            residents: &opening.state().final_demand_principals,
            homes: around.homes,
            offer: around.offer,
        },
        &mut memory,
    )
    .map_err(MaterialBaseError::ClassOrientation)?;
    let sanctuary = oriented.sanctuary().to_vec();
    let informants = oriented.informants().to_vec();
    let found = oriented.found();
    let sides = oriented.sides().clone();
    let mut receipts = read.into_audit_receipts();
    receipts.extend(oriented.into_audit_receipts());
    Ok((
        receipts,
        Some(memory),
        sanctuary,
        informants,
        reading,
        found,
        sides,
    ))
}

/// Closed errors at the material session boundary.
#[derive(Debug)]
pub enum MaterialReplayError {
    Graph(ReplayTickError),
    Material(MaterialWorldError),
    FoundationTick,
    Horizon,
    ClockExhausted,
    StaleCandidate,
    Identity,
    /// The period's causal events do not form a record.
    Events(PeriodEventsError),
}
impl std::fmt::Display for MaterialReplayError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "material replay refused: {self:?}")
    }
}
impl std::error::Error for MaterialReplayError {}
impl From<ReplayTickError> for MaterialReplayError {
    fn from(value: ReplayTickError) -> Self {
        Self::Graph(value)
    }
}
impl From<MaterialWorldError> for MaterialReplayError {
    fn from(value: MaterialWorldError) -> Self {
        Self::Material(value)
    }
}

/// Identity emitted only by successful detached adjudication of both components.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentifiedMaterialTick {
    resolve_tick: u64,
    foundation_digest: [u8; 32],
    graph_tick_content_hash: TickContentHash,
    graph_world_before: [u8; 32],
    graph_world_after: [u8; 32],
    prior_world_hash: [u8; 32],
    result_world_hash: [u8; 32],
    receipt_digest: [u8; 32],
    canonical_bytes: [u8; TICK_IDENTITY_BYTES],
    tick_content_hash: TickContentHash,
}
impl IdentifiedMaterialTick {
    #[must_use]
    pub const fn resolve_tick(&self) -> u64 {
        self.resolve_tick
    }
    #[must_use]
    pub const fn foundation_digest(&self) -> [u8; 32] {
        self.foundation_digest
    }
    #[must_use]
    pub const fn graph_tick_content_hash(&self) -> TickContentHash {
        self.graph_tick_content_hash
    }
    #[must_use]
    pub const fn graph_world_before(&self) -> [u8; 32] {
        self.graph_world_before
    }
    #[must_use]
    pub const fn graph_world_after(&self) -> [u8; 32] {
        self.graph_world_after
    }
    #[must_use]
    pub const fn prior_world_hash(&self) -> [u8; 32] {
        self.prior_world_hash
    }
    #[must_use]
    pub const fn result_world_hash(&self) -> [u8; 32] {
        self.result_world_hash
    }
    #[must_use]
    pub const fn receipt_digest(&self) -> [u8; 32] {
        self.receipt_digest
    }
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
    #[must_use]
    pub const fn tick_content_hash(&self) -> TickContentHash {
        self.tick_content_hash
    }
    /// Decode the closed fixed-width V3 tick identity.
    /// # Errors
    /// Refuses wrong domain/version/length, zero tick or trailing bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, MaterialReplayError> {
        let head = TICK_DOMAIN.len();
        if bytes.len() != head + 12 + 7 * 32
            || !bytes.starts_with(TICK_DOMAIN)
            || bytes[head..head + 4] != 3_u32.to_be_bytes()
        {
            return Err(MaterialReplayError::Identity);
        }
        let resolve_tick = u64::from_be_bytes(
            bytes[head + 4..head + 12]
                .try_into()
                .map_err(|_| MaterialReplayError::Identity)?,
        );
        if resolve_tick == 0 {
            return Err(MaterialReplayError::Identity);
        }
        let mut digests = [[0_u8; 32]; 7];
        for (index, digest) in digests.iter_mut().enumerate() {
            digest.copy_from_slice(&bytes[head + 12 + index * 32..head + 12 + (index + 1) * 32]);
        }
        Ok(Self {
            resolve_tick,
            foundation_digest: digests[0],
            graph_tick_content_hash: TickContentHash::from_bytes(digests[1]),
            graph_world_before: digests[2],
            graph_world_after: digests[3],
            prior_world_hash: digests[4],
            result_world_hash: digests[5],
            receipt_digest: digests[6],
            canonical_bytes: bytes
                .try_into()
                .map_err(|_| MaterialReplayError::Identity)?,
            tick_content_hash: TickContentHash::from_bytes(content_digest::sha256_of(bytes)),
        })
    }
    fn compose(
        foundation: [u8; 32],
        graph: &IdentifiedTickReport,
        prior: &MaterialWorldRegister,
        material: &PreparedMaterialWorld,
    ) -> Result<Self, MaterialReplayError> {
        let resolve_tick = material.register().completed_tick();
        if u64::try_from(graph.result_registers().completed_tick()).ok() != Some(resolve_tick) {
            return Err(MaterialReplayError::Identity);
        }
        let prior_world_hash =
            material_world::nominal_material_world_hash(graph.report().world_before, prior);
        let result_world_hash = material_world::nominal_material_world_hash(
            graph.report().world_after,
            material.register(),
        );
        let receipt_digest = content_digest::sha256_of(material.receipt_bytes());
        let mut canonical_bytes = [0_u8; TICK_IDENTITY_BYTES];
        let head = TICK_DOMAIN.len();
        canonical_bytes[..head].copy_from_slice(TICK_DOMAIN);
        canonical_bytes[head..head + 4].copy_from_slice(&3_u32.to_be_bytes());
        canonical_bytes[head + 4..head + 12].copy_from_slice(&resolve_tick.to_be_bytes());
        for (slot, digest) in canonical_bytes[head + 12..]
            .as_chunks_mut::<32>()
            .0
            .iter_mut()
            .zip([
                foundation,
                *graph.tick_content_hash().as_bytes(),
                graph.report().world_before,
                graph.report().world_after,
                prior_world_hash,
                result_world_hash,
                receipt_digest,
            ])
        {
            slot.copy_from_slice(&digest);
        }
        let tick_content_hash =
            TickContentHash::from_bytes(content_digest::sha256_of(&canonical_bytes));
        Ok(Self {
            resolve_tick,
            foundation_digest: foundation,
            graph_tick_content_hash: graph.tick_content_hash(),
            graph_world_before: graph.report().world_before,
            graph_world_after: graph.report().world_after,
            prior_world_hash,
            result_world_hash,
            receipt_digest,
            canonical_bytes,
            tick_content_hash,
        })
    }
}

/// Sole active owner; no mutable access to either graph or circuit component.
pub struct MaterialReplaySession<G> {
    graph: ReplayTickSession<G>,
    material: Shared<MaterialWorldRegister>,
    catalog: Shared<MaterialCatalog>,
    foundation_digest: [u8; 32],
    duration: CampaignDuration,
    /// The player chose to keep playing past the finite campaign's final period, which stays
    /// its verdict period. Never part of the foundation, so the foundation digest is unchanged.
    continued: bool,
    labor: Shared<StaffingComposition>,
    venue_sources: Vec<AdmittedPublicVenueSource>,
    /// The state and federal forces, recomputed from the captured content at admission and
    /// never stored; a restore keeps them (ADR347 E.2). Boxed, so the session stays the size it
    /// was.
    forces: Box<StateForces>,
    /// The county's government terms (ADR364): captured definitions, held beside the register as
    /// the catalog is, never in its bytes.
    county_government: Option<CountyGovernmentTerms>,
    /// The good that is food (ADR404): captured content, held beside the register as the catalog is, never in
    /// its bytes.
    food: Option<GoodId>,
    /// Derived from the campaign's captured content. A checkpoint restore keeps the same roster.
    grant_opening: Option<Box<GrantOpening>>,
}
/// A period that is committed, for whoever still reads it while play goes on from it: the worlds on both sides of it,
/// and what it reported.
pub struct CommittedPeriod {
    pub identity: IdentifiedMaterialTick,
    pub opening: Shared<MaterialWorldRegister>,
    pub closing: Shared<MaterialWorldRegister>,
    pub report: IdentifiedTickReport,
    pub catalog: Shared<MaterialCatalog>,
    pub labor: Shared<StaffingComposition>,
    /// Whether the player had chosen to keep playing past the final period.
    pub continued: bool,
}
/// Fully prepared candidate; dropping it publishes nothing.
pub struct PreparedMaterialTick<G> {
    graph: PreparedReplayTick<G>,
    material: PreparedMaterialWorld,
    identity: IdentifiedMaterialTick,
    events: PeriodEvents,
}
impl<G> PreparedMaterialTick<G> {
    /// The period's causal events and the decision bodies they name, which
    /// the period commit stores with the marker. They are not hashed.
    #[must_use]
    pub const fn events(&self) -> &PeriodEvents {
        &self.events
    }
    #[must_use]
    pub const fn graph_report(&self) -> &IdentifiedTickReport {
        self.graph.report()
    }
    #[must_use]
    pub const fn material(&self) -> &PreparedMaterialWorld {
        &self.material
    }
    /// Give back the encoded receipts, once the period's storage and its digest are made from them. Taking the period
    /// into the session reads none of them.
    pub fn let_go_of_receipt_bytes(&mut self) {
        self.material.let_go_of_receipt_bytes();
    }
    /// Give back the closing register's bytes, once the period is stored from them. Whoever asks for them later gets
    /// them written again.
    ///
    /// # Errors
    /// Refuses canonical bytes that do not walk.
    pub fn let_go_of_register_bytes(&mut self) -> Result<(), MaterialReplayError> {
        self.material.let_go_of_register_bytes()?;
        Ok(())
    }
    #[must_use]
    pub const fn identity(&self) -> &IdentifiedMaterialTick {
        &self.identity
    }
}
/// Fallible preflight or durable operation; neither publishes any candidate state.
#[derive(Debug)]
pub enum MaterialCommitError<E> {
    Preflight(MaterialReplayError),
    Commit(E),
}

impl<G: GraphSubstrate + CanonicalState + AllocatorState + DetachedCopy> MaterialReplaySession<G> {
    /// Bind a new foundation at tick zero. Existing graph sessions cannot acquire mechanics.
    /// # Errors
    /// Refuses nonzero component clocks, an empty horizon, invalid state, or
    /// BSL writes to staffing-owned fields when staffed labor is selected.
    pub fn new(
        graph: ReplayTickSession<G>,
        material: MaterialWorldRegister,
        catalog: MaterialCatalog,
        foundation_digest: [u8; 32],
        duration: CampaignDuration,
        labor: StaffingComposition,
    ) -> Result<Self, MaterialReplayError> {
        if graph.completed_tick() != 0 || material.completed_tick() != 0 {
            return Err(MaterialReplayError::FoundationTick);
        }
        if duration.validate().is_err() {
            return Err(MaterialReplayError::Horizon);
        }
        if material.catalog_digest() != catalog.catalog_digest() {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        material.validate_city_pd_resolver(&catalog, graph.stable_resolver())?;
        graph.validate_material_cycle()?;
        graph.validate_organizer_cycle(material.organizer_state().is_some())?;
        graph.validate_city_pd_cycle(material.city_pd().is_some())?;
        graph.validate_county_review_cycle(material.county_review().is_some())?;
        graph.validate_material_field_ownership(catalog.company_portfolios.is_some())?;
        let venue_sources = match material.public_venue() {
            Some(history) => vec![crate::public_venue::admit_public_venue_source(
                history,
                crate::public_venue::PublicVenueSourceProof::InitialNotice,
            )
            .map_err(|_| MaterialReplayError::Material(MaterialWorldError::Wire))?],
            None => Vec::new(),
        };
        validate_venue_sources(material.public_venue(), &venue_sources)?;
        Ok(Self {
            graph,
            material: Shared::of(material),
            catalog: Shared::of(catalog),
            foundation_digest,
            duration,
            continued: false,
            labor: Shared::of(labor),
            venue_sources,
            forces: Box::default(),
            county_government: None,
            food: None,
            grant_opening: None,
        })
    }
    /// The session told which good is food, which a graph with food stamps needs (ADR404).
    #[must_use]
    pub const fn with_food(mut self, food: GoodId) -> Self {
        self.food = Some(food);
        self
    }

    /// Bind the grant origins and resident cohorts derived from the admitted campaign.
    /// The financial close reads the current populations from each period's opening.
    #[must_use]
    pub fn with_grant_opening(mut self, grant_opening: GrantOpening) -> Self {
        self.grant_opening = Some(Box::new(grant_opening));
        self
    }

    /// The session with the state and federal forces its admission recomputed (ADR347 E.2).
    /// They are no part of the register's bytes, so the opening's digest does not change.
    /// # Errors
    /// Refuses a malformed force, or forces for a campaign without City PD.
    pub fn with_forces(mut self, forces: StateForces) -> Result<Self, MaterialReplayError> {
        let carried = forces.state_police.is_some() || forces.federal.is_some();
        if forces.validate().is_err() || (carried && self.material.city_pd().is_none()) {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        self.forces = Box::new(forces);
        Ok(self)
    }

    /// The state and federal forces the session carries.
    #[must_use]
    pub fn forces(&self) -> &StateForces {
        &self.forces
    }

    /// The session with the county's government `terms` the campaign captured (ADR364): the
    /// county's period then holds the Commission. A campaign without `[county_government]` gives
    /// none, and its periods run as before.
    /// # Errors
    /// Refuses terms for a world with no county section, or for another county than its own.
    pub fn with_county_government(
        mut self,
        terms: Option<CountyGovernmentTerms>,
    ) -> Result<Self, MaterialReplayError> {
        if let Some(terms) = &terms {
            let county = self
                .material
                .county_review()
                .map(|county| county.config().county);
            if county != Some(terms.county) {
                return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
            }
        }
        self.county_government = terms;
        Ok(self)
    }
    /// The county's government terms this session holds the Commission under, if any.
    #[must_use]
    pub const fn county_government(&self) -> Option<&CountyGovernmentTerms> {
        self.county_government.as_ref()
    }
    #[must_use]
    pub const fn graph_session(&self) -> &ReplayTickSession<G> {
        &self.graph
    }
    /// The staffing composition the session was bound with: the nodes that hold its people.
    #[must_use]
    pub fn labor(&self) -> &StaffingComposition {
        &self.labor
    }
    #[must_use]
    pub fn material(&self) -> &MaterialWorldRegister {
        &self.material
    }
    /// What an engagement at `site` would be dealt in the next period (Contact), under this
    /// session's replay identity and forces; None where the campaign keeps no organizer.
    ///
    /// # Errors
    ///
    /// As [`MaterialWorldRegister::engagement_offer`].
    pub fn engagement_offer(
        &self,
        site: u64,
    ) -> Result<Option<EngagementOffer>, MaterialWorldError> {
        self.material.engagement_offer(
            &self.forces,
            babylon_kernel::replay::RngSeedContext {
                session: self.graph.session_identity(),
                seed: self.graph.rng_seed(),
            },
            site,
        )
    }
    /// The immutable definitions this session advances beneath.
    #[must_use]
    pub fn catalog(&self) -> &MaterialCatalog {
        &self.catalog
    }
    /// The same definitions, for a reader beside play.
    #[must_use]
    pub fn shared_catalog(&self) -> Shared<MaterialCatalog> {
        self.catalog.clone()
    }
    #[must_use]
    pub fn completed_tick(&self) -> u64 {
        self.material.completed_tick()
    }
    #[must_use]
    pub const fn foundation_digest(&self) -> [u8; 32] {
        self.foundation_digest
    }
    /// The captured duration: for a finite campaign its final period is the verdict period.
    #[must_use]
    pub const fn duration(&self) -> CampaignDuration {
        self.duration
    }
    /// The horizon the session advances and restores within: the captured duration, or no
    /// designed stop once the player chose to keep playing past the final period.
    #[must_use]
    pub const fn horizon(&self) -> CampaignDuration {
        self.duration.horizon(self.continued)
    }
    /// The number this campaign's dice are rolled from.
    #[must_use]
    pub const fn rng_seed(&self) -> ReplaySeed {
        self.graph.rng_seed()
    }
    /// Whether the player chose to keep playing past the final period.
    #[must_use]
    pub const fn continued(&self) -> bool {
        self.continued
    }
    /// Run on past the finite campaign's final period. The tick computation never reads the
    /// duration, so later periods replay exactly; the caller records the choice durably first.
    /// # Errors
    /// Refuses a continuous campaign, which has no final period to keep playing past.
    pub fn continue_past_final_period(&mut self) -> Result<(), MaterialReplayError> {
        if self.duration.final_period().is_none() {
            return Err(MaterialReplayError::Horizon);
        }
        self.continued = true;
        Ok(())
    }

    /// Hash the currently held graph and material world under the successor domain.
    /// # Errors
    /// Refuses invalid graph values or nominal component encoding.
    pub fn current_world_hash(&self) -> Result<[u8; 32], MaterialReplayError> {
        let graph = self.graph.graph();
        let hash = graph
            .state_hash()
            .map_err(|_| MaterialReplayError::Identity)?;
        let nominal = crate::world_hash::nominal_world_hash(
            hash,
            self.graph.completed_tick(),
            graph.allocator_cursors(),
            crate::phase_order::schedule_digest().map_err(|_| MaterialReplayError::Identity)?,
        )
        .map_err(|_| MaterialReplayError::Identity)?;
        Ok(material_world::nominal_material_world_hash(
            nominal,
            &self.material,
        ))
    }
    /// Prepare one exact interval, with prior commitments and routed freight governed by V2.
    /// # Errors
    /// Either component failure leaves both live owners and all sinks unchanged.
    pub fn prepare_advance(
        &self,
        actions: &OrderedPracticeActionBatch,
    ) -> Result<PreparedMaterialTick<G>, MaterialReplayError> {
        self.prepare_advance_with_organizer(actions, None)
    }

    /// Prepare the current action batch and optional admitted organizer ruling together.
    /// # Errors
    /// Refuses a foreign ruling, any mismatched canonical input, or a failed detached tick.
    pub fn prepare_advance_with_organizer(
        &self,
        actions: &OrderedPracticeActionBatch,
        commitment: Option<&OrganizerCommitment>,
    ) -> Result<PreparedMaterialTick<G>, MaterialReplayError> {
        self.prepare_advance_with_orders(actions, commitment, None)
    }

    /// Prepare the current action batch with the orders of the period (ADR323), which the register stores as
    /// receipts of the period. In a world that weighs the pay fight the orders are the ones its last close's
    /// weighings wrote, and this close is weighed in turn once every rule has run: the organizer's call standing
    /// after this period's practice is the weighings' call, the organization's own account is the fund that pays
    /// its members strike pay (PF3), and the section keeps the book and the next period's orders. `None` is `prepare_advance_with_organizer`.
    /// # Errors
    /// As `prepare_advance_with_organizer`; `MaterialBase(Order(..))` for orders the close refuses;
    /// `Material(Wire)` for orders given to a world whose own weighings order the period; `Material(PayFight(..))`
    /// for a refusal of the weighings.
    pub fn prepare_advance_with_orders(
        &self,
        actions: &OrderedPracticeActionBatch,
        commitment: Option<&OrganizerCommitment>,
        orders: Option<&PeriodOrders>,
    ) -> Result<PreparedMaterialTick<G>, MaterialReplayError> {
        self.prepare_advance_with_recorded_odds(actions, commitment, orders, None)
    }

    /// Prepare the period with City PD's recorded model odds (Amendment AN; PER-398): the odds
    /// the host recorded after the last close, rolled on the period's keyed draw. `None` is
    /// `prepare_advance_with_orders`, and City PD keeps its rotation.
    /// # Errors
    /// As `prepare_advance_with_orders`; `Material(Wire)` for odds of another actor or period.
    pub fn prepare_advance_with_recorded_odds(
        &self,
        actions: &OrderedPracticeActionBatch,
        commitment: Option<&OrganizerCommitment>,
        orders: Option<&PeriodOrders>,
        city_pd_odds: Option<&CityPdRecordedOdds>,
    ) -> Result<PreparedMaterialTick<G>, MaterialReplayError> {
        if self.horizon().complete(self.completed_tick()) {
            return Err(MaterialReplayError::Horizon);
        }
        if !self.horizon().can_advance(self.completed_tick()) {
            return Err(MaterialReplayError::ClockExhausted);
        }
        validate_venue_sources(self.material.public_venue(), &self.venue_sources)?;
        let weighed_orders = self.material.pay_fight().and_then(PayFightRegister::orders);
        if orders.is_some() && weighed_orders.is_some() {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        let orders = orders.or(weighed_orders);
        let (graph, mut material) = self.graph.prepare_material_advance(
            actions,
            MaterialBaseInputs {
                catalog: &self.catalog,
                opening: &self.material,
                labor: &self.labor,
                commitment,
                venue_sources: &self.venue_sources,
                forces: &self.forces,
                orders,
                county_government: self.county_government.as_ref(),
                city_pd_odds,
                food: self.food,
                grant_opening: self.grant_opening.as_deref(),
            },
        )?;
        if self.material.city_pd().map(|pd| &pd.config)
            != material.register().city_pd().map(|pd| &pd.config)
            || self
                .material
                .county_review()
                .map(CountyReviewRegister::config)
                != material
                    .register()
                    .county_review()
                    .map(CountyReviewRegister::config)
            || self.material.public_venue().map(|venue| &venue.policy)
                != material
                    .register()
                    .public_venue()
                    .map(|venue| &venue.policy)
        {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        validate_venue_sources(material.register().public_venue(), material.venue_sources())?;
        let pay_fight = if self.material.pay_fight().is_some() {
            let register = material.register();
            let asks = match (register.organizer_config(), register.organizer_state()) {
                (Some(config), Some(state)) => PayFightAsks::of(config, state),
                _ => PayFightAsks::default(),
            };
            // The calls as the period opened: one withdrawn in it still stood through its stoppage.
            let stood: Vec<_> = self
                .material
                .organizer_state()
                .into_iter()
                .flat_map(OrganizerState::standing_calls)
                .collect();
            // The contracts' dates of this close, read as the period opened, as the close's staffing read them.
            let renewing = self.material.contract_dates(commitment).renewing;
            Some(material.weigh_pay_fight(
                &self.catalog,
                &asks,
                &stood,
                &renewing,
                self.graph.stable_resolver(),
            )?)
        } else {
            None
        };
        material.seal(&self.catalog, self.graph.stable_resolver())?;
        let identity = IdentifiedMaterialTick::compose(
            self.foundation_digest,
            graph.report(),
            &self.material,
            &material,
        )?;
        let events = crate::causal_events::material_period_events_with_debt(
            &self.material,
            material.register(),
            &self.forces,
            commitment,
            ClosedPay {
                fight: pay_fight.as_ref(),
                steps: material.pay_steps(),
                workplaces: Some(material.workplace_changes()),
                scope: self.graph.stable_resolver().scenario_scope(),
            },
            self.catalog
                .market_clearing
                .as_ref()
                .and_then(|policy| policy.public_debt.as_ref()),
            self.county_government.as_ref(),
        )
        .map_err(MaterialReplayError::Events)?;
        Ok(PreparedMaterialTick {
            graph,
            material,
            identity,
            events,
        })
    }
    /// Preflight all owners, commit once, then publish both components using only infallible moves.
    ///
    /// The callback receives this session's admitting catalog, so a durable
    /// writer can authenticate the stored frame without a second catalog owner.
    /// # Errors
    /// Returns a stale/allocation preflight or the durable operation's precise error.
    pub fn commit_prepared_and_publish<E, F>(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedMaterialTick<G>,
        commit: F,
    ) -> Result<(IdentifiedMaterialTick, ReplayCommitDisposition), MaterialCommitError<E>>
    where
        F: FnOnce(&IdentifiedMaterialTick, &MaterialCatalog) -> Result<ReplayCommitDisposition, E>,
    {
        self.commit_prepared_and_keep(sink, prepared, commit)
            .map(|(period, disposition)| (period.identity, disposition))
    }

    /// As [`Self::commit_prepared_and_publish`], and the period for whoever reads it beside play.
    /// # Errors
    /// The same refusals.
    pub fn commit_prepared_and_keep<E, F>(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedMaterialTick<G>,
        commit: F,
    ) -> Result<(CommittedPeriod, ReplayCommitDisposition), MaterialCommitError<E>>
    where
        F: FnOnce(&IdentifiedMaterialTick, &MaterialCatalog) -> Result<ReplayCommitDisposition, E>,
    {
        if prepared.material.prior_digest() != self.material.digest()
            || prepared.identity.foundation_digest != self.foundation_digest
            || prepared.identity.resolve_tick != self.completed_tick().saturating_add(1)
        {
            return Err(MaterialCommitError::Preflight(
                MaterialReplayError::StaleCandidate,
            ));
        }
        let (report, disposition) = self
            .graph
            .commit_prepared_and_publish(sink, prepared.graph, |_| {
                commit(&prepared.identity, &self.catalog)
            })
            .map_err(|error| match error {
                PreparedReplayCommitError::Preflight(error) => {
                    MaterialCommitError::Preflight(MaterialReplayError::Graph(error))
                }
                PreparedReplayCommitError::Commit(error) => MaterialCommitError::Commit(error),
            })?;
        let (material, venue_sources) = prepared.material.into_parts();
        let opening = std::mem::replace(&mut self.material, Shared::of(material));
        self.venue_sources = venue_sources;
        Ok((
            CommittedPeriod {
                identity: prepared.identity,
                opening,
                closing: self.material.clone(),
                report,
                catalog: self.catalog.clone(),
                labor: self.labor.clone(),
                continued: self.continued,
            },
            disposition,
        ))
    }
}

impl MaterialReplaySession<HypergraphStore> {
    /// Restore checked graph sections and consume one already admitted material register.
    /// # Errors
    /// Every tick or graph restore refusal leaves both live owners unchanged.
    pub fn restore_full_checkpoint(
        &mut self,
        graph_state: &StableGraphState,
        graph_material: &MaterialStateRows,
        graph_registers: &[u8],
        material: MaterialWorldRegister,
    ) -> Result<(), MaterialReplayError> {
        self.restore_full_checkpoint_with_sources(
            graph_state,
            graph_material,
            graph_registers,
            material,
            self.venue_sources.clone(),
        )
    }

    /// Restore using source tokens authenticated against their original committed periods.
    /// # Errors
    /// Refuses missing, duplicate, foreign or unauthenticated source tokens before publication.
    pub fn restore_full_checkpoint_with_sources(
        &mut self,
        graph_state: &StableGraphState,
        graph_material: &MaterialStateRows,
        graph_registers: &[u8],
        material: MaterialWorldRegister,
        venue_sources: Vec<AdmittedPublicVenueSource>,
    ) -> Result<(), MaterialReplayError> {
        let tick = material.completed_tick();
        // A foreign catalog is a provenance refusal of the stored frame, not a
        // horizon refusal; `new` refuses the same discrepancy with `Wire`.
        if material.catalog_digest() != self.catalog.catalog_digest() {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        if material.city_pd().map(|pd| &pd.config) != self.material.city_pd().map(|pd| &pd.config)
            || material.county_review().map(CountyReviewRegister::config)
                != self
                    .material
                    .county_review()
                    .map(CountyReviewRegister::config)
            || material.pay_fight().is_some() != self.material.pay_fight().is_some()
        {
            return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
        }
        // Never adopt another graph session's resolved dossier handles, even
        // when its resolver manifest happens to match this one.
        let material = if material.city_pd().is_some() {
            material.with_city_pd_resolver(&self.catalog, self.graph.stable_resolver())?
        } else {
            material
        };
        validate_venue_sources(material.public_venue(), &venue_sources)?;
        if tick == 0 || !self.horizon().contains(tick) {
            return Err(MaterialReplayError::Horizon);
        }
        let tick = i64::try_from(tick).map_err(|_| MaterialReplayError::Identity)?;
        self.graph
            .restore_full_checkpoint(tick, graph_state, graph_material, graph_registers)?;
        self.material = Shared::of(material);
        self.venue_sources = venue_sources;
        Ok(())
    }
}

fn validate_venue_sources(
    history: Option<&PublicVenueHistory>,
    sources: &[AdmittedPublicVenueSource],
) -> Result<(), MaterialReplayError> {
    use babylon_practice_contract::PublicVenueRecordKind;
    let Some(history) = history else {
        return if sources.is_empty() {
            Ok(())
        } else {
            Err(MaterialReplayError::Material(MaterialWorldError::Wire))
        };
    };
    let expected: BTreeSet<_> = history
        .records
        .iter()
        .filter(|record| {
            record.kind == PublicVenueRecordKind::AuthoredInitialNotice
                || record.kind.organizer_receipt_id().is_some()
        })
        .map(|record| record.source_id)
        .collect();
    let actual: BTreeSet<_> = sources
        .iter()
        .map(|source| source.record().source_id)
        .collect();
    if expected != actual
        || actual.len() != sources.len()
        || sources
            .iter()
            .any(|source| !history.records.contains(source.record()))
    {
        return Err(MaterialReplayError::Material(MaterialWorldError::Wire));
    }
    Ok(())
}

/// Keep who works and who looks for work, by nation and record, for the next period (ADR482), and deal the lumpen that
/// the classes hold over the nations (ADR485). A world without classes does neither. Their homes follow the county's
/// (ADR436).
fn follow_classes(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    memory: Option<&mut ClassHoursRegister>,
    nations: Option<&mut Nations>,
    (homes, sides): (
        &BTreeMap<FinalDemandPrincipalId, HomeStanding>,
        &NationSides,
    ),
) -> Result<Vec<AuditReceipt>, NationsError> {
    let Some(nations) = nations else {
        return Ok(Vec::new());
    };
    let mut writes = nations.follow_homes(graph, context, homes)?;
    if let Some(memory) = memory {
        memory.work = nations.remembered();
        writes.extend(nations.follow_classes(graph, context, sides)?);
    }
    Ok(writes)
}
