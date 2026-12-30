//! The organization's campaign for the county's body (ADR364 R8; elections and government design
//! B.6, C.1-C.4, F.3 step 3).
//!
//! A campaign whose county holds elections carries the county's election terms: the body's seats,
//! the district of the organization's neighbourhood, the hex a canvass knocks at, the Observed
//! filing fee and the elections the calendar dates. The state then keeps an election book: the
//! campaign the organization declared, if any, and the seats it holds. Nothing is written where the
//! county holds no election, and a book nobody declared into is written empty, so a game without a
//! campaign keeps every byte.
//!
//! The acts, each an organizer choice:
//!
//! - Declare: the organization declares a campaign and its programme, the bills it pledges. The
//!   campaign is for the next election whose filing is still open. One campaign stands at a time,
//!   until its count.
//! - File: the organization files a member of its roster for a seat of the body on a road (ADR364
//!   R17, R22). In a party's primary it files up to the period filing closes (MCL 168.163) and pays
//!   the Observed fee (MCL 46.411) from its own account, as it pays bail. Admission refuses only
//!   where the organization has no account; the account is judged when the period resolves, and a
//!   filing the account cannot cover reads [`OrganizerOutcome::FilingFeeShort`] and spends nothing.
//!   A filing that the money covers writes an [`OrganizerCampaignPayment`] the tick moves to the
//!   county's own account. Without party affiliation it files up to the period qualifying petitions
//!   close (MCL 168.590c), with no fee (MCL 168.590), and its petition needs the statute's
//!   signatures: a signature is a household of the district the campaign has reached
//!   ([`petition_signatures`]). In a game without parties no seat has a line, and filing without
//!   affiliation is the county's one road, by the filing period at the fee. An organization stands
//!   once for a seat in a cycle, on one road (MCL 168.695); one that holds a seat stands again only
//!   by filing, and pays what any slate pays (design B.9.2).
//! - Canvass: the organizer knocks at the doors of the neighbourhood hex. A canvass is Organize, a
//!   base practice, so every doctrine line may run a campaign (C.4). It reaches one household, and
//!   one more for each unit of readiness agitation left at the hex for the class the campaign
//!   addresses, which it spends: as a workplace contact reads readiness, a door does.
//! - Members to doors: a standing order. The members' contact hours (ADR363 R2) go to their
//!   workplaces, where they grow the organization, or to doors in the home district, where they
//!   carry the programme, and never both. The order costs the organizer no hours; it stands until it
//!   is changed. Contacts at a workplace carry the programme too: the campaign keeps the households
//!   they reach there.
//! - Move a bill: an organization that holds a seat moves a bill. The motion's bill is a row of the
//!   county's law, in force two periods after the motion resolves (moved in N, voted at N+1, in
//!   force at N+2) if the body passes it.
//!
//! No node of the doctrine tree changes what an act of the campaign costs, and no act needs a node.

use babylon_kernel::H3CellId;
use serde::{Deserialize, Serialize};

use super::nonnegative_decimal_i128;
use super::{
    OrganizerCare, OrganizerChoice, OrganizerCommonLand, OrganizerConfig, OrganizerError,
    OrganizerMemberContacts, OrganizerOrganizationTerms, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerReceipt, OrganizerRefusal, OrganizerState,
    OrganizerStrikeTerms,
};
use crate::{
    CountyDebtOrder, CountyGovernmentTerms, EnactingAct, EventId, FloorStep, GovernmentError,
    LawEffective, LawJurisdiction, LawRow, LawValue, Lever, OrganizationMemberId, PartyLine,
    Programme, ReliefStep, Road, StreetPolicing,
};

/// Observed: the fee a candidate for a county commission pays the county clerk with the filing,
/// $100 (MCL 46.411(3)), in micros.
pub const MICHIGAN_COUNTY_FILING_FEE_MICROS: i128 = 100_000_000;

/// The H3 resolution of the game's hex: the resolution a canvass happens at.
const SITE_RESOLUTION: u8 = 7;

/// Periods from the period a motion resolves in to the period its bill is in force: the body votes
/// in the next period, and the row takes effect in the one after.
const MOTION_TO_FORCE_PERIODS: u64 = 2;

/// The county's election terms as the campaign captures them (ADR364): the county, the body's
/// seats, the district the organization's neighbourhood votes in, the hex a canvass knocks at,
/// the filing fee and the elections the calendar dates in the game. Present only in a campaign
/// whose county holds elections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerElectionTerms {
    /// The county's five-digit GEOID.
    pub county_geoid: String,
    /// The body's seats, numbered from 1.
    pub seats: u16,
    /// The district of the organization's neighbourhood: where a canvass and the members' doors
    /// land.
    pub home_seat: u16,
    /// The H3 cell index of the neighbourhood's hex, where a canvass knocks.
    pub canvass_cell: u64,
    /// Observed: the fee a filing pays, in micros (MCL 46.411).
    #[serde(with = "nonnegative_decimal_i128")]
    pub filing_fee_micros: i128,
    /// The parties' terms, where the county's body is elected on party lines (design B.9). Absent
    /// in a game without parties, and then absent from the bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parties: Option<OrganizerPartyTerms>,
    /// The elections whose count falls in the game, in order.
    pub cycles: Vec<OrganizerElectionCycle>,
}

/// The parties' terms as the campaign sees them: the lines whose primary an organization may file
/// in, and the signatures a qualifying petition needs (design B.9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPartyTerms {
    /// The lines that nominate at the August primary, in the list's order, each once. Michigan's
    /// primary is open, so the organization may file in any of them (Ballotpedia).
    pub primaries: Vec<PartyLine>,
    /// Observed: the signatures a qualifying petition needs (MCL 168.544f's minimum).
    pub petition_signatures: u64,
}

/// One election of the body as the campaign sees it: the period filing in a party's primary
/// closes, the period qualifying petitions close, the period of the general count and the period
/// the members elected take their seats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerElectionCycle {
    pub election_year: u16,
    pub filing_closes: u64,
    pub qualifying_closes: u64,
    pub count: u64,
    pub seated: u64,
}

impl OrganizerElectionTerms {
    /// The election terms of the county's body: its seats, and every election whose count falls by
    /// `final_period`, from the calendar the county's terms keep.
    ///
    /// # Errors
    ///
    /// The refusals of the calendar.
    pub fn of_county(
        terms: &CountyGovernmentTerms,
        home_seat: u16,
        canvass_cell: u64,
        filing_fee_micros: i128,
        final_period: u64,
    ) -> Result<Self, GovernmentError> {
        let cycles = terms
            .calendar
            .cycles_through(final_period)?
            .into_iter()
            .filter(|cycle| cycle.count <= final_period)
            .map(|cycle| OrganizerElectionCycle {
                election_year: cycle.election_year,
                filing_closes: cycle.filing_closes,
                qualifying_closes: cycle.qualifying_closes,
                count: cycle.count,
                seated: cycle.seated,
            })
            .collect();
        let parties = terms.parties.as_ref().map(|parties| OrganizerPartyTerms {
            primaries: PartyLine::ALL
                .into_iter()
                .filter(|line| parties.holds_a_primary(*line))
                .collect(),
            petition_signatures: parties.qualifying_petition_signatures(),
        });
        Ok(Self {
            county_geoid: String::from_utf8(terms.county.to_vec())
                .map_err(|_| GovernmentError::InvalidJurisdiction)?,
            seats: terms.terms.seats,
            home_seat,
            canvass_cell,
            filing_fee_micros,
            parties,
            cycles,
        })
    }

    /// The county's code as the law writes it, where the GEOID is five ASCII digits.
    #[must_use]
    pub fn county(&self) -> Option<[u8; 5]> {
        let county: [u8; 5] = self.county_geoid.as_bytes().try_into().ok()?;
        county.iter().all(u8::is_ascii_digit).then_some(county)
    }

    /// The election of `year`, if the game holds one.
    #[must_use]
    pub fn cycle(&self, year: u16) -> Option<&OrganizerElectionCycle> {
        self.cycles.iter().find(|cycle| cycle.election_year == year)
    }

    /// The next election whose filing is still open in `period` on some road: the one a campaign
    /// declared then runs for.
    #[must_use]
    pub fn open_for(&self, period: u64) -> Option<&OrganizerElectionCycle> {
        self.cycles
            .iter()
            .find(|cycle| self.last_close(cycle) >= period)
    }

    /// The last period a filing for the election `cycle` resolves in, on any road: the qualifying
    /// period where the game has parties, and the filing period otherwise.
    #[must_use]
    pub const fn last_close(&self, cycle: &OrganizerElectionCycle) -> u64 {
        self.closes(cycle, Road::WithoutAffiliation)
    }

    const fn has_seat(&self, seat: u16) -> bool {
        seat >= 1 && seat <= self.seats
    }

    /// Whether a filing on `road` pays the filing fee: in a party's primary (MCL 46.411), and in a
    /// game without parties, where filing without affiliation is the county's one road. A
    /// qualifying petition stands in no fee's place (MCL 168.590).
    #[must_use]
    pub const fn pays_fee(&self, road: Road) -> bool {
        matches!(road, Road::Primary(_)) || self.parties.is_none()
    }

    /// Whether the game holds `road` open to a filing: a line whose primary the game holds, or no
    /// line.
    #[must_use]
    pub fn holds_road(&self, road: Road) -> bool {
        match (road, &self.parties) {
            (Road::WithoutAffiliation, _) => true,
            (Road::Primary(line), Some(parties)) => parties.primaries.contains(&line),
            (Road::Primary(_), None) => false,
        }
    }

    /// The last period a filing on `road` for the election `cycle` resolves in: the filing period
    /// for a party's primary, and the qualifying period without affiliation where the game has
    /// parties.
    #[must_use]
    pub const fn closes(&self, cycle: &OrganizerElectionCycle, road: Road) -> u64 {
        match (road, &self.parties) {
            (Road::WithoutAffiliation, Some(_)) => cycle.qualifying_closes,
            _ => cycle.filing_closes,
        }
    }
}

/// The signatures `campaign`'s qualifying petition holds for `seat` (design B.9.2): the households
/// of the seat's district the campaign has reached since it was declared, for the canvasser who
/// reached a household carried the petition. Its doors land in the home district. The people of a
/// workplace live anywhere in the county, so the households its members' contacts reached at work
/// fall one part in each district, by exact division with the remainder given out in seat order,
/// as the count's own districts are drawn ([`crate::district_share`]). A member household that no
/// door or contact of the campaign reached signed nothing.
#[must_use]
pub fn petition_signatures(
    terms: &OrganizerElectionTerms,
    campaign: &OrganizerCampaign,
    seat: u16,
) -> u64 {
    let doors = if seat == terms.home_seat {
        campaign.doors
    } else {
        0
    };
    let at_work = campaign
        .workplaces
        .iter()
        .fold(0_u64, |sum, row| sum.saturating_add(row.households));
    let at_work = crate::district_share(at_work, terms.seats, seat).unwrap_or(0);
    doors.saturating_add(at_work)
}

/// An hourly rate a bill pledges, in micros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerRate {
    #[serde(with = "nonnegative_decimal_i128")]
    pub hourly_micros: i128,
}

/// What one unit of county relief a bill pledges pays a period, in micros.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerReliefUnit {
    #[serde(with = "nonnegative_decimal_i128")]
    pub unit_micros: i128,
}

/// One bill on the county's place levers (design D.2): a pay floor for the county's own workers, the
/// claim a short county pays first, a pay floor for the employers in the county, or what the
/// county's relief pays for one unit a period (the Director's ruling of 19 December 2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerBill {
    CountyPayFloor(OrganizerRate),
    OrderWhenShort(CountyDebtOrder),
    PrivatePayFloor(OrganizerRate),
    CountyRelief(OrganizerReliefUnit),
    /// How the police go after the street (ADR492).
    StreetPolicing(StreetPolicing),
}

impl OrganizerBill {
    /// Whether the bill moves its lever to something: a rate above nothing.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        match self {
            Self::CountyPayFloor(rate) | Self::PrivatePayFloor(rate) => rate.hourly_micros > 0,
            Self::OrderWhenShort(_) | Self::StreetPolicing(_) => true,
            Self::CountyRelief(unit) => unit.unit_micros > 0,
        }
    }

    /// The lever the bill moves.
    #[must_use]
    pub const fn lever(self) -> Lever {
        match self {
            Self::CountyPayFloor(_) => Lever::CountyPayFloor,
            Self::OrderWhenShort(_) => Lever::OrderWhenShort,
            Self::PrivatePayFloor(_) => Lever::PrivatePayFloor,
            Self::CountyRelief(_) => Lever::CountyRelief,
            Self::StreetPolicing(_) => Lever::StreetPolicing,
        }
    }

    /// The bill as a row of the county's law in force from `from_period`, enacted by `act`.
    ///
    /// # Errors
    ///
    /// The refusals of [`LawRow::validate`].
    pub fn row(
        self,
        county: [u8; 5],
        from_period: u64,
        act: EventId,
    ) -> Result<LawRow, GovernmentError> {
        let floor = |rate: OrganizerRate| {
            LawValue::Floor(vec![FloorStep {
                from_period,
                hourly_micros: rate.hourly_micros,
            }])
        };
        let value = match self {
            Self::CountyPayFloor(rate) | Self::PrivatePayFloor(rate) => floor(rate),
            Self::OrderWhenShort(order) => LawValue::DebtOrder(order),
            Self::StreetPolicing(policy) => LawValue::Policing(policy),
            Self::CountyRelief(unit) => LawValue::ReliefUnit(vec![ReliefStep {
                from_period,
                unit_micros: unit.unit_micros,
            }]),
        };
        let lever = self.lever();
        let row = LawRow {
            jurisdiction: LawJurisdiction::Place(county),
            lever,
            scope: lever.scope(),
            value,
            band: None,
            effective: LawEffective {
                from: from_period,
                until: None,
            },
            enacting_act: EnactingAct::Event(act),
        };
        row.validate()?;
        Ok(row)
    }
}

/// The bills a campaign pledges, at most one a lever (design B.6). A programme pledges at least one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerProgramme {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_pay_floor: Option<OrganizerRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_when_short: Option<CountyDebtOrder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_pay_floor: Option<OrganizerRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub county_relief: Option<OrganizerReliefUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street_policing: Option<StreetPolicing>,
}

impl OrganizerProgramme {
    /// The programme's bills, in the list's order of levers.
    #[must_use]
    pub fn bills(self) -> Vec<OrganizerBill> {
        self.county_pay_floor
            .map(OrganizerBill::CountyPayFloor)
            .into_iter()
            .chain(self.order_when_short.map(OrganizerBill::OrderWhenShort))
            .chain(self.private_pay_floor.map(OrganizerBill::PrivatePayFloor))
            .chain(self.county_relief.map(OrganizerBill::CountyRelief))
            .chain(self.street_policing.map(OrganizerBill::StreetPolicing))
            .collect()
    }

    /// Whether the programme pledges a bill, and each bill moves its lever to something.
    #[must_use]
    pub fn is_valid(self) -> bool {
        let bills = self.bills();
        !bills.is_empty() && bills.into_iter().all(OrganizerBill::is_valid)
    }

    /// The programme as the count weighs it: each bill a row of the county's law in force from
    /// `from_period`, enacted by `act`.
    ///
    /// # Errors
    ///
    /// The refusals of [`OrganizerBill::row`] and [`Programme::new`].
    pub fn programme(
        self,
        county: [u8; 5],
        from_period: u64,
        act: EventId,
    ) -> Result<Programme, GovernmentError> {
        Programme::new(
            self.bills()
                .into_iter()
                .map(|bill| bill.row(county, from_period, act))
                .collect::<Result<_, _>>()?,
        )
    }
}

/// Where the members' contact hours go: to their workplaces, to doors in the home district for a campaign
/// (design B.6), to common land (ADR441), to a care program, or to a strike at another workplace (ADR506). Never to two
/// of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerMemberHours {
    #[default]
    Workplaces,
    Doors,
    CommonLand,
    /// They look after the county's people who go without care: a clinic, a school, someone to mind the children.
    Care,
    /// The members who work elsewhere give their hours to the strike at this workplace (ADR506 R7).
    Strike(OrganizerStrikeTerms),
}

/// A member of the roster filed for a seat: the seat, the member, the road, the period the filing
/// resolved and its receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCandidacy {
    pub seat: u16,
    pub member: OrganizationMemberId,
    pub road: Road,
    pub filed_period: u64,
    pub receipt_id: [u8; 32],
}

/// The households the members' contacts reached at one workplace while the campaign stood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerWorkplaceReach {
    pub workplace: OrganizerStrikeTerms,
    pub households: u64,
}

/// The campaign the organization declared: when and by which receipt, the election it runs for, its
/// programme, the candidacies it filed in seat order, where its members' hours go, and the
/// households its doors and its members' workplace contacts reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCampaign {
    pub declared_period: u64,
    pub declared_by: [u8; 32],
    pub election_year: u16,
    pub programme: OrganizerProgramme,
    pub candidacies: Vec<OrganizerCandidacy>,
    pub members_to: OrganizerMemberHours,
    /// The households reached at doors in the home district: by canvass and by members' hours.
    pub doors: u64,
    /// The households the members' contacts reached at each workplace, in site and unit order.
    pub workplaces: Vec<OrganizerWorkplaceReach>,
}

/// The organization's election book, present exactly where the campaign has election terms: the
/// campaign it declared, and the seats of the body it holds, in seat order. Neither is written
/// while empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerElectionBook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campaign: Option<OrganizerCampaign>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seats: Vec<u16>,
}

/// The fee one filing owes the county, from the organization's own account. The tick consumes it
/// and moves the money as an organization payment; the contract moves none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCampaignPayment {
    /// The receipt of the filing that owes the fee.
    pub receipt_id: [u8; 32],
    /// The organization's account that pays.
    pub payer_account_id: [u8; 32],
    /// The seat filed for.
    pub seat: u16,
    /// The filing fee, in micros. Always positive.
    #[serde(with = "nonnegative_decimal_i128")]
    pub amount_micros: i128,
}

/// A bill the organization moved from its seat: the row the body votes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMotion {
    pub receipt_id: [u8; 32],
    pub bill: LawRow,
}

/// The organization's own account, where the campaign gives it one: the account member dues fill.
fn organization_account(config: &OrganizerConfig) -> Option<[u8; 32]> {
    config
        .collection
        .as_ref()
        .map(|collection| collection.organization_account_id)
}

/// Check the election terms: a county, a body with seats, a home district among them, a hex of the
/// game's resolution, a fee, and elections in order whose filing closes before the count and whose
/// members are seated after it.
pub(super) fn validate_terms(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    let Some(terms) = &config.election else {
        return Ok(());
    };
    let hex = H3CellId::try_from(terms.canvass_cell)
        .is_ok_and(|cell| cell.resolution() == SITE_RESOLUTION);
    let cycles = terms.cycles.iter().all(|cycle| {
        cycle.filing_closes >= 1
            && cycle.filing_closes <= cycle.qualifying_closes
            && cycle.qualifying_closes < cycle.count
            && cycle.count < cycle.seated
    }) && terms.cycles.windows(2).all(|pair| {
        pair[0].election_year < pair[1].election_year && pair[0].seated < pair[1].filing_closes
    });
    let parties = terms.parties.as_ref().is_none_or(|parties| {
        !parties.primaries.is_empty()
            && parties.primaries.windows(2).all(|pair| pair[0] < pair[1])
            && parties.petition_signatures > 0
    });
    if terms.county().is_none()
        || !parties
        || terms.seats == 0
        || !terms.has_seat(terms.home_seat)
        || !hex
        || terms.filing_fee_micros <= 0
        || terms.cycles.is_empty()
        || terms.cycles.len() > super::contract::MAX_ORGANIZER_ROWS
        || !cycles
    {
        return Err(OrganizerError::InvalidConfig);
    }
    Ok(())
}

/// The opening book of a config with election terms: no campaign and no seat.
pub(super) fn opening_book(config: &OrganizerConfig) -> Option<OrganizerElectionBook> {
    config
        .election
        .as_ref()
        .map(|_| OrganizerElectionBook::default())
}

/// Check that the state keeps a book exactly where the config has terms, and that the book is of
/// those terms: seats of the body in order, and a campaign for one of its elections, declared in
/// the state's past, with valid pledges, candidacies in seat order filed by the close of filing,
/// and workplaces in order.
pub(super) fn validate_book_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    let (terms, book) = match (&config.election, &state.election) {
        (None, None) => return Ok(()),
        (Some(terms), Some(book)) => (terms, book),
        _ => return Err(OrganizerError::InvalidState),
    };
    if book.seats.len() > usize::from(terms.seats) {
        return Err(OrganizerError::SizeLimit);
    }
    let seats = book.seats.iter().all(|seat| terms.has_seat(*seat))
        && book.seats.windows(2).all(|pair| pair[0] < pair[1]);
    if !seats {
        return Err(OrganizerError::InvalidState);
    }
    let Some(campaign) = &book.campaign else {
        return Ok(());
    };
    if campaign.candidacies.len() > usize::from(terms.seats)
        || campaign.workplaces.len() > super::contract::MAX_ORGANIZER_ROWS
    {
        return Err(OrganizerError::SizeLimit);
    }
    let cycle = terms
        .cycle(campaign.election_year)
        .ok_or(OrganizerError::InvalidState)?;
    let candidacies = campaign.candidacies.iter().all(|row| {
        terms.has_seat(row.seat)
            && terms.holds_road(row.road)
            && row.filed_period >= campaign.declared_period
            && row.filed_period <= state.period
            && row.filed_period <= terms.closes(cycle, row.road)
            && row.receipt_id != [0; 32]
    }) && campaign
        .candidacies
        .windows(2)
        .all(|pair| pair[0].seat < pair[1].seat);
    let workplaces = campaign.workplaces.iter().all(|row| row.households > 0)
        && campaign.workplaces.windows(2).all(|pair| {
            (pair[0].workplace.site_id, pair[0].workplace.unit_id)
                < (pair[1].workplace.site_id, pair[1].workplace.unit_id)
        });
    if campaign.declared_period == 0
        || campaign.declared_period > state.period
        || campaign.declared_period > terms.last_close(cycle)
        || campaign.declared_by == [0; 32]
        || !campaign.programme.is_valid()
        || !candidacies
        || !workplaces
    {
        return Err(OrganizerError::InvalidState);
    }
    Ok(())
}

/// The campaign that stands in `period`: declared, and its count not yet taken.
fn standing<'a>(
    config: &OrganizerConfig,
    state: &'a OrganizerState,
    period: u64,
) -> Option<&'a OrganizerCampaign> {
    let terms = config.election.as_ref()?;
    state
        .election
        .as_ref()?
        .campaign
        .as_ref()
        .filter(|campaign| {
            terms
                .cycle(campaign.election_year)
                .is_some_and(|cycle| cycle.count >= period)
        })
}

/// Where the members' contact hours go in the state's period: to common land, a care program or a strike while the order
/// that sent them there stands, else to doors while a campaign's order sends them there, else to their workplaces.
pub(super) fn members_go(config: &OrganizerConfig, state: &OrganizerState) -> OrganizerMemberHours {
    if state.members_on_common_land {
        return OrganizerMemberHours::CommonLand;
    }
    if state.members_giving_care {
        return OrganizerMemberHours::Care;
    }
    if let Some(place) = state.members_at_strike {
        return OrganizerMemberHours::Strike(place);
    }
    standing(config, state, state.period).map_or(OrganizerMemberHours::Workplaces, |campaign| {
        campaign.members_to
    })
}

/// Whether the roster holds a member slice that can give contact hours (ADR363 R2): the campaign
/// keeps a book, writes contact hours, offers a call and takes dues.
pub(super) fn has_members_to_send(config: &OrganizerConfig, state: &OrganizerState) -> bool {
    let (Some(terms), Some(book)) = (&config.organization, &state.organization) else {
        return false;
    };
    terms.member_contact_hours > 0
        && config.strike.is_some()
        && config.dues.is_some()
        && book.roster.members().any(|member| member.slice.is_some())
}

/// What the organization knows of its members' work on common land, where they can tend some (ADR441).
pub(super) fn common_land(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Option<OrganizerCommonLand> {
    config
        .organization
        .filter(|terms| terms.common_land_hours > 0)?;
    Some(OrganizerCommonLand {
        ordered: state.members_on_common_land,
        hours: journal.common_land_hours(),
        members: has_members_to_send(config, state),
    })
}

/// What the organization knows of its members' care program, where the campaign offers one.
pub(super) fn care(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Option<OrganizerCare> {
    config.organization?.care?;
    Some(OrganizerCare {
        ordered: state.members_giving_care,
        hours: journal.care_hours(),
        members: has_members_to_send(config, state),
    })
}

/// Whether the members' hours go to one of the programs that take the hours of their own: common land or care.
const fn at_a_program(state: &OrganizerState) -> bool {
    state.members_on_common_land || state.members_giving_care
}

/// The organizer hours an act of the campaign costs: a contact's hours for every act but the
/// members' order, which costs none. `None` for a choice that is no act of the campaign.
pub(super) const fn act_hours(config: &OrganizerConfig, choice: OrganizerChoice) -> Option<u64> {
    match choice {
        OrganizerChoice::DeclareCampaign { .. }
        | OrganizerChoice::FileCandidacy { .. }
        | OrganizerChoice::Canvass { .. }
        | OrganizerChoice::MoveBill { .. } => Some(config.contact_hours),
        OrganizerChoice::SendMembers { .. } => Some(0),
        _ => None,
    }
}

/// The refusal the campaign gives a choice that resolves in `period`: none for a choice that is no
/// act of the campaign.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
    period: u64,
) -> Option<OrganizerRefusal> {
    act_hours(config, choice)?;
    if let Some(admitted) = order_without_a_campaign(config, state, choice) {
        return admitted.err();
    }
    let (Some(terms), Some(book)) = (&config.election, &state.election) else {
        return Some(OrganizerRefusal::CampaignUnavailable);
    };
    let campaign = standing(config, state, period);
    match choice {
        OrganizerChoice::DeclareCampaign { programme } => {
            if !programme.is_valid() {
                Some(OrganizerRefusal::InvalidCommand)
            } else if campaign.is_some() {
                Some(OrganizerRefusal::CampaignStanding)
            } else if terms.open_for(period).is_none() {
                Some(OrganizerRefusal::CampaignUnavailable)
            } else {
                None
            }
        }
        OrganizerChoice::MoveBill { bill } => {
            if !bill.is_valid() {
                Some(OrganizerRefusal::InvalidCommand)
            } else if book.seats.is_empty() {
                Some(OrganizerRefusal::NoSeat)
            } else {
                None
            }
        }
        _ => {
            let Some(campaign) = campaign else {
                return Some(OrganizerRefusal::NoCampaign);
            };
            act_refusal(config, state, terms, campaign, choice, period)
        }
    }
}

/// Whether an order that sends the members to common land (ADR441), a care program or a strike (ADR506), or brings them
/// back, is admitted; it needs no campaign. `None` for every other choice.
fn order_without_a_campaign(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<Result<(), OrganizerRefusal>> {
    let OrganizerChoice::SendMembers { to } = choice else {
        return None;
    };
    let offers =
        |of: fn(&OrganizerOrganizationTerms) -> bool| config.organization.as_ref().is_some_and(of);
    match to {
        OrganizerMemberHours::CommonLand if !offers(|terms| terms.common_land_hours > 0) => {
            Some(Err(OrganizerRefusal::InvalidCommand))
        }
        OrganizerMemberHours::Care if !offers(|terms| terms.care.is_some()) => {
            Some(Err(OrganizerRefusal::InvalidCommand))
        }
        OrganizerMemberHours::CommonLand | OrganizerMemberHours::Care => {
            Some(if has_members_to_send(config, state) {
                Ok(())
            } else {
                Err(OrganizerRefusal::NoMemberToName)
            })
        }
        OrganizerMemberHours::Strike(place) => {
            Some(super::strike_help::refusal(config, state, place).map_or(Ok(()), Err))
        }
        OrganizerMemberHours::Workplaces
            if at_a_program(state) || state.members_at_strike.is_some() =>
        {
            Some(Ok(()))
        }
        OrganizerMemberHours::Workplaces | OrganizerMemberHours::Doors => None,
    }
}

/// The refusal of a filing, a canvass or the members' order, where a campaign stands.
fn act_refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    terms: &OrganizerElectionTerms,
    campaign: &OrganizerCampaign,
    choice: OrganizerChoice,
    period: u64,
) -> Option<OrganizerRefusal> {
    match choice {
        OrganizerChoice::FileCandidacy { seat, member, road } => {
            let closes = terms
                .cycle(campaign.election_year)
                .map_or(0, |cycle| terms.closes(cycle, road));
            let on_roster = state
                .organization
                .as_ref()
                .is_some_and(|book| book.roster.member(member).is_some());
            let signatures_needed = match (&terms.parties, road) {
                (Some(parties), Road::WithoutAffiliation) => parties.petition_signatures,
                _ => 0,
            };
            if !terms.has_seat(seat) || !terms.holds_road(road) {
                Some(OrganizerRefusal::InvalidCommand)
            } else if period > closes {
                Some(OrganizerRefusal::PastFilingPeriod)
            } else if !on_roster {
                Some(OrganizerRefusal::NoMemberToName)
            } else if campaign.candidacies.iter().any(|row| row.seat == seat) {
                Some(OrganizerRefusal::CandidacyStands)
            } else if petition_signatures(terms, campaign, seat) < signatures_needed {
                Some(OrganizerRefusal::PetitionShort)
            } else if terms.pays_fee(road) && organization_account(config).is_none() {
                Some(OrganizerRefusal::FilingFeeUncovered)
            } else {
                None
            }
        }
        OrganizerChoice::Canvass { site } => {
            (site != terms.canvass_cell).then_some(OrganizerRefusal::InvalidCommand)
        }
        OrganizerChoice::SendMembers { .. } => {
            (!has_members_to_send(config, state)).then_some(OrganizerRefusal::NoMemberToName)
        }
        _ => None,
    }
}

/// The outcome an act of the campaign resolves to when its hours are paid. `None` for the members'
/// order, which pays no hours, and for every other choice.
pub(super) const fn issued(choice: OrganizerChoice) -> Option<OrganizerOutcome> {
    match choice {
        OrganizerChoice::DeclareCampaign { .. } => Some(OrganizerOutcome::CampaignDeclared),
        OrganizerChoice::FileCandidacy { .. } => Some(OrganizerOutcome::CandidacyFiled),
        OrganizerChoice::Canvass { .. } => Some(OrganizerOutcome::CanvassMade),
        OrganizerChoice::MoveBill { .. } => Some(OrganizerOutcome::BillMoved),
        _ => None,
    }
}

/// Whether a filing in `choice` finds the organization's account short of the fee: the account is
/// judged when the period resolves, before any hour is spent.
pub(super) fn fee_short(
    config: &OrganizerConfig,
    choice: OrganizerChoice,
    funds_micros: i128,
) -> bool {
    let OrganizerChoice::FileCandidacy { road, .. } = choice else {
        return false;
    };
    config.election.as_ref().is_some_and(|terms| {
        terms.pays_fee(road)
            && (organization_account(config).is_none() || funds_micros < terms.filing_fee_micros)
    })
}

/// The campaign the period's acts change: the one standing.
fn standing_mut<'a>(
    config: &OrganizerConfig,
    state: &'a mut OrganizerState,
    period: u64,
) -> Result<&'a mut OrganizerCampaign, OrganizerError> {
    standing(config, state, period).ok_or(OrganizerError::InvalidCommitment)?;
    state
        .election
        .as_mut()
        .and_then(|book| book.campaign.as_mut())
        .ok_or(OrganizerError::InvalidCommitment)
}

/// An act of the campaign whose hours were paid: write what it did into the book and the period's
/// evidence. The receipt carries the period and its identity.
pub(super) fn resolved(
    config: &OrganizerConfig,
    next: &mut OrganizerState,
    receipt: &OrganizerReceipt,
    entries: &mut OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let terms = config
        .election
        .as_ref()
        .ok_or(OrganizerError::InvalidCommitment)?;
    let period = receipt.period;
    match receipt.choice {
        OrganizerChoice::DeclareCampaign { programme } => {
            let cycle = terms
                .open_for(period)
                .ok_or(OrganizerError::InvalidCommitment)?;
            let book = next
                .election
                .as_mut()
                .ok_or(OrganizerError::InvalidCommitment)?;
            book.campaign = Some(OrganizerCampaign {
                declared_period: period,
                declared_by: receipt.receipt_id,
                election_year: cycle.election_year,
                programme,
                candidacies: vec![],
                members_to: OrganizerMemberHours::Workplaces,
                doors: 0,
                workplaces: vec![],
            });
        }
        OrganizerChoice::FileCandidacy { seat, member, road } => {
            let campaign = standing_mut(config, next, period)?;
            campaign.candidacies.push(OrganizerCandidacy {
                seat,
                member,
                road,
                filed_period: period,
                receipt_id: receipt.receipt_id,
            });
            campaign.candidacies.sort_by_key(|row| row.seat);
            if terms.pays_fee(road) {
                entries.campaign_payment = Some(OrganizerCampaignPayment {
                    receipt_id: receipt.receipt_id,
                    payer_account_id: organization_account(config)
                        .ok_or(OrganizerError::InvalidCommitment)?,
                    seat,
                    amount_micros: terms.filing_fee_micros,
                });
            }
        }
        OrganizerChoice::Canvass { site } => {
            let ready = spend_readiness(config, next, site)?;
            let campaign = standing_mut(config, next, period)?;
            campaign.doors = campaign
                .doors
                .checked_add(1)
                .and_then(|doors| doors.checked_add(u64::from(ready)))
                .ok_or(OrganizerError::Arithmetic)?;
        }
        OrganizerChoice::MoveBill { bill } => {
            let county = terms.county().ok_or(OrganizerError::InvalidConfig)?;
            let from = period
                .checked_add(MOTION_TO_FORCE_PERIODS)
                .ok_or(OrganizerError::Arithmetic)?;
            entries.motion = Some(OrganizerMotion {
                receipt_id: receipt.receipt_id,
                bill: bill
                    .row(county, from, EventId(receipt.receipt_id))
                    .map_err(|_| OrganizerError::InvalidCommitment)?,
            });
        }
        _ => return Err(OrganizerError::InvalidCommitment),
    }
    Ok(())
}

/// Spend every unit of readiness the campaign's class holds at the canvass's hex, and return how
/// many stood. A campaign without agitation terms holds none.
fn spend_readiness(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    site: u64,
) -> Result<u32, OrganizerError> {
    let (Some(target), Some(book)) = (super::agitation::target(config), &mut state.agitation)
    else {
        return Ok(0);
    };
    let cell = H3CellId::try_from(site).map_err(|_| OrganizerError::InvalidCommitment)?;
    let units = book.units(cell, target);
    if units > 0 && !book.spend(cell, target, units) {
        return Err(OrganizerError::InvalidState);
    }
    Ok(units)
}

/// The members' order resolved: their hours go where it says from this period on.
pub(super) fn send_members(
    config: &OrganizerConfig,
    next: &mut OrganizerState,
    to: OrganizerMemberHours,
    period: u64,
) -> Result<(), OrganizerError> {
    next.prison_work = None;
    let sent = |state: &OrganizerState| at_a_program(state) || state.members_at_strike.is_some();
    let were_sent = sent(next);
    next.members_on_common_land = to == OrganizerMemberHours::CommonLand;
    next.members_giving_care = to == OrganizerMemberHours::Care;
    next.members_at_strike = match to {
        OrganizerMemberHours::Strike(place) => Some(place),
        _ => None,
    };
    let campaign = if sent(next) {
        OrganizerMemberHours::Workplaces
    } else {
        to
    };
    // An order about a program or a strike stands without a campaign; one that stands forgets its doors.
    if (were_sent || sent(next)) && standing(config, next, period).is_none() {
        return Ok(());
    }
    standing_mut(config, next, period)?.members_to = campaign;
    Ok(())
}

/// The members' contacts of the period carry the programme where a campaign stands: the households
/// reached at doors count as doors, and those reached at a workplace as that workplace's reach.
pub(super) fn record_member_contacts(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    contacts: &[OrganizerMemberContacts],
) -> Result<(), OrganizerError> {
    if contacts.iter().all(|row| row.standing) || standing(config, state, state.period).is_none() {
        return Ok(());
    }
    let period = state.period;
    let campaign = standing_mut(config, state, period)?;
    // The hours given at a prison or to a program carry no programme (ADR452, ADR441).
    for row in contacts.iter().filter(|row| row.at_doors || row.at_work()) {
        if row.at_doors {
            campaign.doors = campaign
                .doors
                .checked_add(row.households_reached)
                .ok_or(OrganizerError::Arithmetic)?;
            continue;
        }
        let key = (row.workplace.site_id, row.workplace.unit_id);
        match campaign.workplaces.binary_search_by_key(&key, |reach| {
            (reach.workplace.site_id, reach.workplace.unit_id)
        }) {
            Ok(index) => {
                let reach = &mut campaign.workplaces[index];
                reach.households = reach
                    .households
                    .checked_add(row.households_reached)
                    .ok_or(OrganizerError::Arithmetic)?;
            }
            Err(index) => campaign.workplaces.insert(
                index,
                OrganizerWorkplaceReach {
                    workplace: row.workplace,
                    households: row.households_reached,
                },
            ),
        }
    }
    Ok(())
}

/// The money the period's filing owes, which the period's later acts cannot also spend.
pub(super) fn owed_micros(entries: &OrganizerPeriodJournalEntries) -> i128 {
    entries
        .campaign_payment
        .as_ref()
        .map_or(0, |payment| payment.amount_micros)
}

/// Check the period's evidence of the campaign: a payment exactly where a filing that pays the fee
/// was made, naming its receipt, its seat, the fee and the organization's own account; a motion
/// exactly where a bill was moved, naming its receipt and the row its bill makes.
pub(super) fn validate_entries(
    config: &OrganizerConfig,
    entries: &OrganizerPeriodJournalEntries,
) -> Result<(), OrganizerError> {
    let filed: Vec<&OrganizerReceipt> = entries
        .receipts()
        .filter(|receipt| receipt.outcome == OrganizerOutcome::CandidacyFiled)
        .filter(|receipt| match (receipt.choice, &config.election) {
            (OrganizerChoice::FileCandidacy { road, .. }, Some(terms)) => terms.pays_fee(road),
            _ => true,
        })
        .collect();
    let payment = match (
        filed.as_slice(),
        &entries.campaign_payment,
        &config.election,
    ) {
        ([], None, _) => true,
        ([receipt], Some(payment), Some(terms)) => match receipt.choice {
            OrganizerChoice::FileCandidacy { seat, .. } => {
                payment.receipt_id == receipt.receipt_id
                    && payment.seat == seat
                    && payment.amount_micros == terms.filing_fee_micros
                    && Some(payment.payer_account_id) == organization_account(config)
            }
            _ => false,
        },
        _ => false,
    };
    let moved: Vec<&OrganizerReceipt> = entries
        .receipts()
        .filter(|receipt| receipt.outcome == OrganizerOutcome::BillMoved)
        .collect();
    let motion = match (moved.as_slice(), &entries.motion, &config.election) {
        ([], None, _) => true,
        ([receipt], Some(motion), Some(terms)) => match (receipt.choice, terms.county()) {
            (OrganizerChoice::MoveBill { bill }, Some(county)) => {
                motion.receipt_id == receipt.receipt_id
                    && receipt
                        .period
                        .checked_add(MOTION_TO_FORCE_PERIODS)
                        .is_some_and(|from| {
                            bill.row(county, from, EventId(receipt.receipt_id))
                                .is_ok_and(|row| row == motion.bill)
                        })
            }
            _ => false,
        },
        _ => false,
    };
    if payment && motion {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// Whether a receipt reports an outcome of the campaign for a choice that is not the act it
/// reports.
pub(super) const fn outcome_without_act(receipt: &OrganizerReceipt) -> bool {
    match receipt.outcome {
        OrganizerOutcome::CampaignDeclared => {
            !matches!(receipt.choice, OrganizerChoice::DeclareCampaign { .. })
        }
        OrganizerOutcome::CandidacyFiled | OrganizerOutcome::FilingFeeShort => {
            !matches!(receipt.choice, OrganizerChoice::FileCandidacy { .. })
        }
        OrganizerOutcome::CanvassMade => !matches!(receipt.choice, OrganizerChoice::Canvass { .. }),
        OrganizerOutcome::MembersSent => !matches!(
            receipt.choice,
            OrganizerChoice::SendMembers { .. } | OrganizerChoice::SendToPrison { .. }
        ),
        OrganizerOutcome::BillMoved => !matches!(receipt.choice, OrganizerChoice::MoveBill { .. }),
        _ => false,
    }
}
