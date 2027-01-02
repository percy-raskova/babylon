//! What a closed period shows the organization's meeting of the workplaces of its slices (ADR348,
//! ADR360): the household groups paid a wage where the period's contact was made, what each member
//! slice and each invited slice is paid at its own workplace, what membership would bring an
//! invited slice while a call stands at its workplace (the strike pay its fund would pay, and the
//! rise the call asks, R10), the rise a call asks for each member slice where it stands, weighing
//! whether to stay (R10), and what the fund paid each member.
//!
//! The rules live in `babylon_practice_contract::resolve_organization_period`. This module only
//! reads the receipts of the close and splits a group's figures at a workplace over its slices
//! there exactly, by cumulative floors in member order.
use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::shares;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, GoesWithout, GoodId,
    HouseholdTimeAccounting, HouseholdWeighing, LaborCompensation, MaterialCircuitState,
    MonetaryCircuit, OrganizationAccountId, PayFightBook, SiteId, Stoppage, UnitId,
};
use babylon_practice_contract::{
    BenefitKind, MemberSlice, MembershipBenefit, OrganizationBook, OrganizationBrought,
    OrganizationCareFacts, OrganizationMember, OrganizationMemberId, OrganizationOffTheJobFacts,
    OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace, OrganizerConfig,
    OrganizerState, OrganizerStrikeCall, OrganizerStrikeTerms,
};

use super::pay_fight::{self, GroupWorkers, PayFightReceipts};
use super::MaterialWorldError;

/// A group's member slices at one workplace, in member order.
type GroupSlices = Vec<(OrganizationMemberId, MemberSlice)>;

/// The rows the meeting borrows as its [`OrganizationWorkplace`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct WorkplaceFacts {
    pools: Vec<OrganizationPoolFacts>,
    slices: Vec<OrganizationSliceFacts>,
    strike_pay: Vec<OrganizationBrought>,
    walked_out: Vec<OrganizationMemberId>,
    care: Vec<OrganizationCareFacts>,
}

impl WorkplaceFacts {
    /// The facts as the meeting reads them.
    pub(super) fn workplace(&self) -> OrganizationWorkplace<'_> {
        OrganizationWorkplace {
            pools: &self.pools,
            slices: &self.slices,
            strike_pay: &self.strike_pay,
            walked_out: &self.walked_out,
            care: &self.care,
        }
    }
}

/// Everything the workplace's facts are read from.
pub(super) struct Reading<'a> {
    /// The state after the close.
    pub(super) state: &'a MaterialCircuitState,
    /// The period closed, whose meeting sits.
    pub(super) period: u64,
    pub(super) config: &'a OrganizerConfig,
    /// The organizer's state as the period opened: its roster and invitations.
    pub(super) opening: &'a OrganizerState,
    /// The calls of the strike standing after the period's practice, if any.
    pub(super) calls: &'a [OrganizerStrikeCall],
    pub(super) receipts: &'a PayFightReceipts,
    /// The weighings' book as the period opened: what is asked where a call stands.
    pub(super) book: &'a PayFightBook,
    /// The workplace of the county the period's accepted act organized at (ADR360 R3), whose groups
    /// a contact made there reaches; none for every other act, whose contact reaches the
    /// organization's own workplace.
    pub(super) organized_at: Option<OrganizerStrikeTerms>,
}

/// A workplace and its unit of hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    site_id: SiteId,
    unit_id: UnitId,
}

impl Place {
    const fn of(terms: OrganizerStrikeTerms) -> Self {
        Self {
            site_id: SiteId::from_bytes(terms.site_id),
            unit_id: UnitId::from_bytes(terms.unit_id),
        }
    }

    const fn of_slice(slice: &MemberSlice) -> Self {
        Self {
            site_id: SiteId::from_bytes(slice.site_id),
            unit_id: UnitId::from_bytes(slice.unit_id),
        }
    }

    fn holds(self, site_id: SiteId, unit_id: UnitId) -> bool {
        (self.site_id, self.unit_id) == (site_id, unit_id)
    }
}

/// The organization's account, and the call standing after the period's practice at each workplace
/// where one stands (ADR506).
struct Terms {
    organization: OrganizationAccountId,
    called: BTreeMap<Place, OrganizerStrikeCall>,
}

/// The workplaces' facts for the meeting of `reading.period`. A campaign without a book, strike
/// terms, dues or an account of its own, or a state without money, has none.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn facts(reading: &Reading<'_>) -> Result<WorkplaceFacts, MaterialWorldError> {
    let (Some(_), Some(strike), Some(_), Some(collection), CircuitAccounting::Monetary(economy)) = (
        &reading.opening.organization,
        reading.config.strike,
        reading.config.dues,
        &reading.config.collection,
        &reading.state.accounting,
    ) else {
        return Ok(WorkplaceFacts::default());
    };
    let own = Place::of(strike);
    let terms = Terms {
        organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
        called: reading
            .calls
            .iter()
            .map(|call| (call.workplace.map_or(own, Place::of), *call))
            .collect(),
    };
    let reached = reading.organized_at.map_or(own, Place::of);
    let care = care(reading, economy)?;
    let mut places = places(reading, reached);
    // The worker of a home the program carried is asked wherever in the county they work.
    if care.iter().any(|row| row.given > 0) {
        let county = &reading.config.county_workplaces;
        places.extend(county.iter().map(|row| Place::of(row.workplace)));
    }
    let pools = pools(economy, &places, &reading.receipts.workers)?;
    let mut slices = member_slices(reading, economy, &terms)?;
    slices.extend(invited_slices(reading, economy, &terms)?);
    slices.sort_by_key(|row| row.member);
    Ok(WorkplaceFacts {
        strike_pay: strike_pay(reading, &terms)?,
        walked_out: walked_out(reading),
        care,
        pools,
        slices,
    })
}

/// The care of each household group of the organization's county in the period (ADR190): what its people needed, what they
/// went without once the paid providers and the members' program had come, and what the program gave. None where the
/// members have no program, or where no provider asks a price.
///
/// A group's homes where nobody is paid are those it has beyond its workers on the rolls anywhere.
fn care(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
) -> Result<Vec<OrganizationCareFacts>, MaterialWorldError> {
    let bad = MaterialWorldError::Arithmetic;
    let care = reading.config.organization.and_then(|terms| terms.care);
    let (Some(care), Some(election), Some(recurring)) =
        (care, &reading.config.election, &economy.recurring)
    else {
        return Ok(Vec::new());
    };
    let is_care = |good: GoodId, unit: UnitId| {
        (good.as_bytes(), unit.as_bytes()) == (care.good_id, care.unit_id)
    };
    let prices = reading.receipts.service_prices.iter();
    let price = prices
        .filter(|row| is_care(row.good_id, row.unit_id))
        .map(|row| row.price.micro_units())
        .min();
    let county = election.county().and_then(|county| {
        let county = std::str::from_utf8(&county).ok()?;
        format!("county:{county}").parse::<EconomicLocation>().ok()
    });
    let (Some(price), Some(county)) = (price, county) else {
        return Ok(Vec::new());
    };
    let mut workers: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
    for row in &reading.receipts.workers {
        let all = workers.entry(row.household).or_default();
        *all = all.checked_add(row.workers).ok_or(bad)?;
    }
    let mut facts = Vec::new();
    let here = reading.state.final_demand_principals.iter();
    for principal in here.filter(|row| row.location == county) {
        let homes = recurring.households.iter();
        let homes = homes
            .filter(|row| row.principal_id == principal.id)
            .map(|row| row.households)
            .sum();
        let service = reading
            .receipts
            .services
            .iter()
            .find(|row| row.principal_id == principal.id && is_care(row.good_id, row.unit_id));
        let Some(service) = service.filter(|row| row.required_quantity > 0 && homes > 0) else {
            continue;
        };
        let given = reading.receipts.harvests.iter();
        let given: u64 = given
            .filter(|row| row.household == principal.id && is_care(row.good_id, row.unit_id))
            .map(|row| row.quantity)
            .sum();
        let paid = workers.get(&principal.id).copied().unwrap_or(0);
        facts.push(OrganizationCareFacts {
            household: principal.id.as_bytes(),
            homes,
            unpaid_homes: homes.saturating_sub(paid),
            needed: service.required_quantity,
            // The members come after the paid providers, so what they gave is in what those left unmet.
            short: service.unmet_quantity.saturating_sub(given),
            given,
            price_micros: price,
        });
    }
    facts.sort_by_key(|row| row.household);
    Ok(facts)
}

/// Whether a group's row of workers is one of the groups paid a wage at `place` with workers there
/// as the next period opens.
fn working_there(economy: &MonetaryCircuit, place: Place, row: &GroupWorkers) -> bool {
    place.holds(row.site_id, row.unit_id) && row.workers > 0 && waged(economy, place, row.household)
}

/// The workplaces whose groups the meeting reads (ADR360 R3, ADR363 R2): the one the period's
/// contact reaches, each where the opening book holds a member slice or an invited one, which
/// weighs a rise on its own hours there and whose contacts reach its fellow workers there, and
/// each where the organization won a contract.
fn places(reading: &Reading<'_>, reached: Place) -> BTreeSet<Place> {
    let mut places = BTreeSet::from([reached]);
    if let Some(book) = &reading.opening.organization {
        places.extend(
            book.roster
                .members()
                .filter_map(|member| member.slice.as_ref().map(Place::of_slice)),
        );
        places.extend(
            book.pending_invitations
                .iter()
                .filter_map(|row| row.slice.as_ref().map(Place::of_slice)),
        );
        places.extend(book.contracts.iter().map(|contract| Place {
            site_id: SiteId::from_bytes(contract.site_id),
            unit_id: UnitId::from_bytes(contract.unit_id),
        }));
    }
    places
}

/// A group at a workplace as the meeting's pools are ordered: workplace, unit, then household.
type PlacedGroup = ([u8; 32], [u8; 32], [u8; 32]);

/// The household groups paid a wage at each of `places` with workers there as the next period
/// opens, one row a group at a workplace, in workplace and principal order.
fn pools(
    economy: &MonetaryCircuit,
    places: &BTreeSet<Place>,
    workers: &[GroupWorkers],
) -> Result<Vec<OrganizationPoolFacts>, MaterialWorldError> {
    // Each group at a workplace: its workers there, and the hours of one.
    let mut groups: BTreeMap<PlacedGroup, (u64, u64)> = BTreeMap::new();
    for place in places {
        for row in workers
            .iter()
            .filter(|row| working_there(economy, *place, row))
        {
            let group = groups
                .entry((
                    place.site_id.as_bytes(),
                    place.unit_id.as_bytes(),
                    row.household.as_bytes(),
                ))
                .or_insert((0, row.hours_per_worker));
            group.0 = group
                .0
                .checked_add(row.workers)
                .ok_or(MaterialWorldError::Arithmetic)?;
        }
    }
    Ok(groups
        .into_iter()
        .map(
            |((site_id, unit_id, household), (workers, hours_per_worker))| OrganizationPoolFacts {
                household,
                site_id,
                unit_id,
                workers,
                hours_per_worker,
            },
        )
        .collect())
}

/// Whether `household`'s people are paid a wage at `place`.
fn waged(economy: &MonetaryCircuit, place: Place, household: FinalDemandPrincipalId) -> bool {
    economy.employment.iter().any(|row| {
        row.payee == household
            && place.holds(row.site_id, row.unit_id)
            && matches!(row.compensation, LaborCompensation::Wage(_))
    })
}

/// `amount` split over `slices` by their households, cumulative floors in their order.
fn split_over(
    amount: i128,
    slices: &[(OrganizationMemberId, MemberSlice)],
) -> Result<Vec<i128>, MaterialWorldError> {
    let total = u128::try_from(amount.max(0)).map_err(|_| MaterialWorldError::Arithmetic)?;
    let parts: Vec<u64> = slices.iter().map(|(_, slice)| slice.households).collect();
    let base = parts
        .iter()
        .try_fold(0_u64, |sum, part| sum.checked_add(*part))
        .ok_or(MaterialWorldError::Arithmetic)?;
    let split = shares::cumulative_floor_shares(total, &parts, base)
        .ok_or(MaterialWorldError::Arithmetic)?;
    split
        .parts
        .into_iter()
        .map(|part| i128::try_from(part).map_err(|_| MaterialWorldError::Arithmetic))
        .collect()
}

/// The members of `book` on the job: a cadre off it has no part in the crew's pay or its strike pay (ADR505).
fn on_the_job(book: &OrganizationBook) -> impl Iterator<Item = &OrganizationMember> {
    book.roster
        .members()
        .filter(|member| member.off_the_job.is_none())
}

/// The slices on the job of each group at each workplace, on the opening roster, in member order.
fn slices_by_share(reading: &Reading<'_>) -> BTreeMap<([u8; 32], Place), GroupSlices> {
    let mut shares: BTreeMap<([u8; 32], Place), GroupSlices> = BTreeMap::new();
    if let Some(book) = &reading.opening.organization {
        for member in on_the_job(book) {
            if let Some(slice) = member.slice {
                shares
                    .entry((member.household, Place::of_slice(&slice)))
                    .or_default()
                    .push((member.id, slice));
            }
        }
    }
    shares
}

/// The slices on the job of each group at the workplaces `at` holds, on the opening roster, in member
/// order.
fn slices_at(
    reading: &Reading<'_>,
    at: impl Fn(SiteId, UnitId) -> bool,
) -> BTreeMap<[u8; 32], GroupSlices> {
    let mut groups: BTreeMap<[u8; 32], GroupSlices> = BTreeMap::new();
    if let Some(book) = &reading.opening.organization {
        for member in on_the_job(book) {
            if let Some(slice) = member.slice.filter(|slice| {
                at(
                    SiteId::from_bytes(slice.site_id),
                    UnitId::from_bytes(slice.unit_id),
                )
            }) {
                groups
                    .entry(member.household)
                    .or_default()
                    .push((member.id, slice));
            }
        }
    }
    groups
}

/// Each member slice's pay of the period, net of the wage tax to come: the pay of its share's own
/// hours at its workplace as the close took dues on it, split over the group's slices there by
/// their households (ADR360 R5). A share that was out was paid nothing. While a call stands at the
/// workplace, each also carries the rise it asks, which a member weighing whether to stay counts
/// as an invited slice does (ADR348 R10).
fn member_slices(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
) -> Result<Vec<OrganizationSliceFacts>, MaterialWorldError> {
    let mut facts = Vec::new();
    let free = contact_free_hours(reading, economy)?;
    for ((household, place), slices) in slices_by_share(reading) {
        let principal = FinalDemandPrincipalId::from_bytes(household);
        let asked = asked_rise(reading, economy, terms, place, principal)?
            .map(|(_, rise)| rise.micro_units())
            .filter(|rise| *rise > 0);
        let step = demand_step(economy, place, principal)?;
        let net = reading
            .receipts
            .share_pay
            .iter()
            .find(|row| {
                row.household == principal
                    && row.organization == terms.organization
                    && place.holds(row.site_id, row.unit_id)
            })
            .map_or(0, |row| row.net_wages.micro_units());
        for ((member, _), pay) in slices.iter().zip(split_over(net, &slices)?) {
            facts.push(OrganizationSliceFacts {
                member: *member,
                pay_per_period_micros: pay,
                offered: None,
                asked_rise_micros_per_hour: asked,
                demand_step_micros_per_hour: step,
                contact_free_hours: free.get(member).copied().unwrap_or(0),
                off_the_job: None,
            });
        }
    }
    // A cadre off the job is paid no wage and weighs nothing (ADR503 R7, ADR505).
    let off = reading.opening.organization.iter().flat_map(|book| {
        book.roster
            .members()
            .filter(|member| member.off_the_job.is_some())
    });
    for member in off {
        facts.push(OrganizationSliceFacts {
            member: member.id,
            pay_per_period_micros: 0,
            offered: None,
            asked_rise_micros_per_hour: None,
            demand_step_micros_per_hour: None,
            contact_free_hours: free.get(&member.id).copied().unwrap_or(0),
            off_the_job: off_the_job(reading, terms, member.id),
        });
    }
    Ok(facts)
}

/// What the period's receipts show of `member` off the job; none where they had no place on the rolls.
fn off_the_job(
    reading: &Reading<'_>,
    terms: &Terms,
    member: OrganizationMemberId,
) -> Option<OrganizationOffTheJobFacts> {
    reading
        .receipts
        .off_the_job
        .iter()
        .find(|row| {
            row.order.organization == terms.organization && row.order.person == member.to_bytes()
        })
        .map(|row| OrganizationOffTheJobFacts {
            hours: row.hours,
            keep_micros: row.order.keep.micro_units(),
        })
}

/// One step of pay an hour on the rate of `household`'s people at `place`, in micros: what an
/// organizing demand standing there asks for each step (ADR363 R1). None where they are paid no
/// wage there, or a wage a step of which is nothing.
///
/// # Errors
/// `PayFight` on overflow.
fn demand_step(
    economy: &MonetaryCircuit,
    place: Place,
    household: FinalDemandPrincipalId,
) -> Result<Option<i128>, MaterialWorldError> {
    let LaborCompensation::Wage(rate) = rate_of(economy, place, household) else {
        return Ok(None);
    };
    let step =
        babylon_material_circuit::national_pay_step(rate).map_err(MaterialWorldError::PayFight)?;
    Ok(Some(step.micro_units()).filter(|step| *step > 0))
}

/// The hours each member slice's households have free for contacts in the period (ADR363 R2): the
/// hours its group's time receipt of the period left free for contribution, less the
/// contributions already debited from them, split over the group's member slices at every
/// workplace by their households, cumulative floors in member order (ADR348 R2), the rest of the
/// group keeping the remainder. A cadre off the job has the job's hours besides (ADR505). A world that models no household time, or a group with no receipt
/// of the period, has none.
///
/// # Errors
/// `Arithmetic` on overflow.
fn contact_free_hours(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
) -> Result<BTreeMap<OrganizationMemberId, u64>, MaterialWorldError> {
    let mut free = BTreeMap::new();
    let (HouseholdTimeAccounting::Modeled(time), Some(book)) =
        (&economy.household_time, &reading.opening.organization)
    else {
        return Ok(free);
    };
    let mut groups: BTreeMap<[u8; 32], Vec<(OrganizationMemberId, u64)>> = BTreeMap::new();
    for member in book.roster.members() {
        if let Some(slice) = member.slice {
            groups
                .entry(member.household)
                .or_default()
                .push((member.id, slice.households));
        }
    }
    for (household, slices) in groups {
        let principal = FinalDemandPrincipalId::from_bytes(household);
        let Some(receipt) = time
            .receipts
            .iter()
            .find(|row| row.principal_id == principal && row.period == reading.period)
        else {
            continue;
        };
        let mut left = receipt.contribution_available_hours;
        for row in &time.contributions {
            if row.period == reading.period && row.contribution.principal_id == principal {
                left = left.saturating_sub(row.contribution.hours);
            }
        }
        // The hours of those off the job are theirs alone: they are no part of what the group's households share. One
        // the organization fed has them free for its work; one who looked for work spent them on that (ADR505).
        let mut own = BTreeMap::new();
        for row in reading
            .receipts
            .off_the_job
            .iter()
            .filter(|row| row.household == principal)
        {
            let hours = row.hours.min(left);
            left -= hours;
            if row.order.keep.micro_units() > 0 {
                own.insert(OrganizationMemberId::from_bytes(row.order.person), hours);
            }
        }
        let parts: Vec<u64> = slices.iter().map(|(_, households)| *households).collect();
        let held = parts
            .iter()
            .try_fold(0_u64, |sum, part| sum.checked_add(*part))
            .ok_or(MaterialWorldError::Arithmetic)?;
        let group = pay_fight::group_households(reading.state, principal).unwrap_or(held);
        let split = shares::cumulative_floor_shares(u128::from(left), &parts, held.max(group))
            .ok_or(MaterialWorldError::Arithmetic)?;
        for ((member, _), hours) in slices.iter().zip(split.parts) {
            let shared = u64::try_from(hours).map_err(|_| MaterialWorldError::Arithmetic)?;
            free.insert(
                *member,
                shared
                    .checked_add(own.get(member).copied().unwrap_or(0))
                    .ok_or(MaterialWorldError::Arithmetic)?,
            );
        }
    }
    Ok(free)
}

/// Each invited slice's pay of the period at its own workplace, net of the wage tax to come, and
/// what the fund would pay it for the next period out while a call stands there, where it would
/// stop.
fn invited_slices(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
) -> Result<Vec<OrganizationSliceFacts>, MaterialWorldError> {
    let Some(book) = &reading.opening.organization else {
        return Ok(Vec::new());
    };
    let organization = reading.config.controlled_actor_id;
    let mut facts = Vec::new();
    for invitation in &book.pending_invitations {
        let Some(slice) = invitation.slice else {
            continue;
        };
        let place = Place::of_slice(&slice);
        let household = FinalDemandPrincipalId::from_bytes(invitation.household);
        let hours_per_worker = reading
            .receipts
            .workers
            .iter()
            .find(|row| row.household == household && working_there(economy, place, row))
            .map_or(0, |row| row.hours_per_worker);
        let hours = slice
            .households
            .checked_mul(hours_per_worker)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let gross = hours_pay(reading, place, household, hours)?;
        let net = babylon_material_circuit::wages_net_of_tax(reading.state, household, gross)
            .map_err(|_| MaterialWorldError::Arithmetic)?;
        let member = invitation.member_id(organization);
        let asked = asked_rise(reading, economy, terms, place, household)?;
        // What the fund has left is read only where a call stands at the slice's workplace.
        let fund_left = if asked.is_some() {
            fund_after_members(reading, economy, terms, place)?
        } else {
            0
        };
        facts.push(OrganizationSliceFacts {
            member,
            pay_per_period_micros: net.micro_units(),
            offered: offer(reading, economy, &slice, household, hours, fund_left, asked)?.map(
                |money| MembershipBenefit {
                    source_receipt: offer_receipt(reading.period, member, money),
                    period: reading.period.saturating_add(1),
                    kind: BenefitKind::StrikePay,
                    money_micros: money,
                },
            ),
            asked_rise_micros_per_hour: asked
                .map(|(_, rise)| rise.micro_units())
                .filter(|rise| *rise > 0),
            demand_step_micros_per_hour: demand_step(economy, place, household)?,
            // An invited slice is not yet a member: it gives no contact hours.
            contact_free_hours: 0,
            off_the_job: None,
        });
    }
    Ok(facts)
}

/// The pay of `hours` of a group's hours at `place` in the period: the wages its people there
/// accrued, times `hours` over the hours they offered, rounded down.
fn hours_pay(
    reading: &Reading<'_>,
    place: Place,
    household: FinalDemandPrincipalId,
    hours: u64,
) -> Result<Currency, MaterialWorldError> {
    let (mut wages, mut offered) = (0_i128, 0_u64);
    for row in reading
        .receipts
        .member_labor_use
        .iter()
        .filter(|row| row.payee == household && place.holds(row.site_id, row.unit_id))
    {
        wages = wages
            .checked_add(row.accrued_wages.micro_units())
            .ok_or(MaterialWorldError::Arithmetic)?;
        offered = offered
            .checked_add(row.available_hours)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    if offered == 0 {
        return Ok(Currency::from_micro_units(0));
    }
    wages
        .checked_mul(i128::from(hours.min(offered)))
        .map(|product| product / i128::from(offered))
        .map(Currency::from_micro_units)
        .ok_or(MaterialWorldError::Arithmetic)
}

/// What the organization's account would have left for strike pay after a period out of its
/// current members at `place`: its cash less their pay there, never less than nothing.
fn fund_after_members(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
    place: Place,
) -> Result<i128, MaterialWorldError> {
    let cash = economy
        .book
        .cash(AccountId::Organization(terms.organization))
        .map_or(0, Currency::micro_units);
    let whole = pay_fight::member_households(reading.config, reading.opening);
    let shares = pay_fight::member_shares(
        reading.config,
        reading.opening,
        reading.state,
        &reading.receipts.workers,
        &BTreeSet::new(),
    )?;
    let mut owed = 0_i128;
    for terms_row in economy
        .employment
        .iter()
        .filter(|row| place.holds(row.site_id, row.unit_id) && whole.contains(&row.payee))
    {
        let hours = economy
            .member_labor
            .iter()
            .find(|row| row.member_id == terms_row.member_id && row.period == reading.state.period)
            .map_or(0, |row| row.available_hours);
        owed = owed
            .checked_add(pay_of(terms_row.compensation, hours)?)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    for share in shares
        .iter()
        .filter(|row| place.holds(row.site_id, row.unit_id))
    {
        owed = owed
            .checked_add(pay_of(
                rate_of(economy, place, share.household),
                share.hours,
            )?)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(cash.saturating_sub(owed).max(0))
}

/// The rate of an hour of `household`'s people at `place`; no wage where they are paid none.
fn rate_of(
    economy: &MonetaryCircuit,
    place: Place,
    household: FinalDemandPrincipalId,
) -> LaborCompensation {
    economy
        .employment
        .iter()
        .find(|row| row.payee == household && place.holds(row.site_id, row.unit_id))
        .map_or(LaborCompensation::UnpaidFamily, |row| row.compensation)
}

/// The pay of `hours` at `compensation`: a wage's rate times the hours, nothing otherwise.
fn pay_of(compensation: LaborCompensation, hours: u64) -> Result<i128, MaterialWorldError> {
    match compensation {
        LaborCompensation::Wage(rate) => rate
            .micro_units()
            .checked_mul(i128::from(hours))
            .ok_or(MaterialWorldError::Arithmetic),
        LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => Ok(0),
    }
}

/// The rate of an hour of `household`'s people at `place`, and what the call standing there asks
/// an hour above it (PF10): what the weighings' book asks where the call has been weighed, or the
/// steps the call wrote of the national step of pay on that rate where it was put in the period
/// that closed. None where no call stands at `place`, a call at another workplace asking nothing
/// here (ADR349 R4), or where its people there are paid no wage.
///
/// # Errors
/// `PayFight` or `Arithmetic` on overflow.
fn asked_rise(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
    place: Place,
    household: FinalDemandPrincipalId,
) -> Result<Option<(Currency, Currency)>, MaterialWorldError> {
    let (Some(call), LaborCompensation::Wage(rate)) =
        (terms.called.get(&place), rate_of(economy, place, household))
    else {
        return Ok(None);
    };
    let rise = if let Some(ask) = reading.book.asks().get(&(place.site_id, place.unit_id)) {
        ask.asked_rate
            .checked_sub(rate)
            .map_err(|_| MaterialWorldError::Arithmetic)?
    } else {
        let step = babylon_material_circuit::national_pay_step(rate)
            .map_err(MaterialWorldError::PayFight)?;
        step.micro_units()
            .checked_mul(i128::from(call.asked_steps))
            .map(Currency::from_micro_units)
            .ok_or(MaterialWorldError::Arithmetic)?
    };
    Ok(Some((rate, rise)))
}

/// What the fund would pay an invited slice for a period out while a call stands at its workplace
/// (PF3, PF5): the pay of its hours or what the fund has left after the current members there,
/// whichever is less, counted only where PF5 would have the slice stop on it, with its households'
/// part of its group's cash and nothing yet lost. None where no call stands at its workplace
/// (`asked`, the rate there and what the call asks above it): a call at another workplace pays no
/// strike pay here (ADR349 R4).
fn offer(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    slice: &MemberSlice,
    household: FinalDemandPrincipalId,
    hours: u64,
    fund_left: i128,
    asked: Option<(Currency, Currency)>,
) -> Result<Option<i128>, MaterialWorldError> {
    let Some((rate, rise)) = asked else {
        return Ok(None);
    };
    let pay = pay_of(LaborCompensation::Wage(rate), hours)?;
    let offered = pay.min(fund_left);
    if offered <= 0 {
        return Ok(None);
    }
    let cash = economy
        .book
        .cash(AccountId::Household(household))
        .map_or(0, Currency::micro_units)
        .max(0);
    let group = pay_fight::group_households(reading.state, household).unwrap_or(slice.households);
    let parts = shares::cumulative_floor_shares(
        u128::try_from(cash).map_err(|_| MaterialWorldError::Arithmetic)?,
        &[slice.households],
        slice.households.max(group),
    )
    .ok_or(MaterialWorldError::Arithmetic)?;
    let slice_cash = i128::try_from(parts.parts[0]).map_err(|_| MaterialWorldError::Arithmetic)?;
    let stops = babylon_material_circuit::household_stops(&HouseholdWeighing {
        rise: rise.max(Currency::from_micro_units(0)),
        cash: Currency::from_micro_units(slice_cash),
        fund_pay: Currency::from_micro_units(offered),
        goes_without: GoesWithout::No,
        hours,
        rate,
        cost_within_year: Currency::from_micro_units(0),
    })
    .map_err(MaterialWorldError::PayFight)?;
    Ok((stops == Stoppage::Stops).then_some(offered))
}

/// The receipt that names what the fund would pay an invited slice: a digest of the period, the
/// slice and the money.
fn offer_receipt(period: u64, member: OrganizationMemberId, money: i128) -> [u8; 32] {
    let mut bytes = b"babylon.org-strike-pay-offer.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&member.to_bytes());
    bytes.extend_from_slice(&money.to_be_bytes());
    content_digest::sha256_of(&bytes)
}

/// The members whose hours the close shows withheld where a call stood as the period opened, in member order
/// (ADR509): a household that is a member whole where its people there stopped, and each slice on the job of a share
/// the last weighings sent out. The rest of a group stopping beside a share that works says nothing of the share.
fn walked_out(reading: &Reading<'_>) -> Vec<OrganizationMemberId> {
    let Some(book) = &reading.opening.organization else {
        return Vec::new();
    };
    let organization = reading.config.controlled_actor_id;
    let mut out = BTreeSet::new();
    for (site_id, unit_id) in reading.book.asks().keys().copied() {
        let place = Place { site_id, unit_id };
        let slices = slices_at(reading, |site, unit| place.holds(site, unit));
        for row in &reading.receipts.withheld {
            if row.site_id != site_id || row.withheld_hours == 0 {
                continue;
            }
            let whole = OrganizationMemberId::derive(organization, row.payee.as_bytes());
            if book.roster.member(whole).is_some() {
                out.insert(whole);
            } else if reading.book.share_is_out(row.payee, site_id, unit_id) {
                out.extend(
                    slices
                        .get(&row.payee.as_bytes())
                        .into_iter()
                        .flatten()
                        .map(|(member, _)| *member),
                );
            }
        }
    }
    out.into_iter().collect()
}

/// What the fund paid each member at the period's opening (PF3): a payment to a household that is
/// a member whole is that member's; a payment to a group with slices at the workplace where the
/// call stood when the payment was ordered, the one asked in the weighings' book as the period
/// opened (ADR349 R4), is split over its slices there by their households. In member, period and
/// receipt order.
fn strike_pay(
    reading: &Reading<'_>,
    terms: &Terms,
) -> Result<Vec<OrganizationBrought>, MaterialWorldError> {
    let Some(book) = &reading.opening.organization else {
        return Ok(Vec::new());
    };
    let organization = reading.config.controlled_actor_id;
    let asks = reading.book.asks();
    let groups = slices_at(reading, |site_id, unit_id| {
        asks.contains_key(&(site_id, unit_id))
    });
    let mut rows = Vec::new();
    for payment in reading
        .receipts
        .fund_payments
        .iter()
        .filter(|row| row.order.organization == terms.organization)
    {
        let household = payment.order.household.as_bytes();
        let whole = OrganizationMemberId::derive(organization, household);
        let paid: Vec<(OrganizationMemberId, i128)> = if book.roster.member(whole).is_some() {
            vec![(whole, payment.order.amount.micro_units())]
        } else if let Some(slices) = groups.get(&household) {
            slices
                .iter()
                .map(|(member, _)| *member)
                .zip(split_over(payment.order.amount.micro_units(), slices)?)
                .collect()
        } else {
            Vec::new()
        };
        for (member, money) in paid.into_iter().filter(|(_, money)| *money > 0) {
            let mut bytes = b"babylon.org-strike-pay.v1\0".to_vec();
            bytes.extend_from_slice(&reading.period.to_be_bytes());
            bytes.extend_from_slice(&household);
            bytes.extend_from_slice(&payment.transfer_ordinal.to_be_bytes());
            bytes.extend_from_slice(&member.to_bytes());
            rows.push(OrganizationBrought {
                member,
                benefit: MembershipBenefit {
                    source_receipt: content_digest::sha256_of(&bytes),
                    period: reading.period,
                    kind: BenefitKind::StrikePay,
                    money_micros: money,
                },
            });
        }
    }
    rows.sort_by_key(|row| (row.member, row.benefit.period, row.benefit.source_receipt));
    Ok(rows)
}
