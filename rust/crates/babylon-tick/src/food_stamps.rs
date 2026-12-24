//! Food stamps across the period boundary (ADR404): what each county household earned, saved and needs at
//! one close, and what the rule `vitality/food-stamps` then decides that the country's fund owes it.
//!
//! The close leaves the evidence on each county household's node, in whole dollars and living persons. The
//! rule, in the next period's vitality phase, writes the dollars owed and the persons they cover, and this
//! module carries them to that period's close as claims on the program. It decides nothing.
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::EffectExecutor;
use babylon_bsl::types::{BslType, FieldKind};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, FoodAidClaim,
    GoodId, HouseholdNeedBasis, MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition,
    MonetaryCircuit, MoneyLocation, MoneyTransferPurpose, PublicProgram, PublicProgramTerms,
    RecurringEconomy, UnitId,
};
use std::collections::BTreeMap;

/// The household's living persons. `household/persons` is the opening's count, which no rule may rewrite.
pub const PERSONS: &str = "household/living-persons";
/// Its homes. `household/households` is the opening's count, likewise.
pub const HOMES: &str = "household/homes";
/// What the household's needs cost a period at the prices its sellers post.
pub const NEEDS_COST: &str = "household/needs-cost";
/// The part of that cost that is food.
pub const FOOD_COST: &str = "household/food-cost";
/// What the household was paid in the period, less the tax on it and without food stamps.
pub const INCOME: &str = "household/income";
/// The money it held as the period closed.
pub const SAVINGS: &str = "household/savings";
/// Its persons under 16.
pub const CHILDREN: &str = "household/children";
/// Its persons looking for work who were not laid off within the program's limit of periods.
pub const OUT_OF_WORK: &str = "household/out-of-work";
/// What the next close leaves for the rule, in the order it is written.
pub const EVIDENCE: [&str; 8] = [
    PERSONS,
    HOMES,
    NEEDS_COST,
    FOOD_COST,
    INCOME,
    SAVINGS,
    CHILDREN,
    OUT_OF_WORK,
];
/// The dollars the rule decided the household is owed.
pub const STAMPS: &str = "household/food-stamps";
/// The persons they cover.
pub const COVERED: &str = "household/food-stamps-persons";
/// The rule that decides who is owed food stamps.
pub const DECISION_RULE: &str = "vitality/food-stamps";
/// The native writer of what the rule reads.
pub const EVIDENCE_RULE: &str = "vitality/need-evidence";

const MICROS_A_DOLLAR: i128 = 1_000_000;

/// Why food stamps could not cross the period boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoodStampsError {
    /// A field is missing from the declarations or is not of its type.
    Field(&'static str),
    /// The state holds the program and the session was not told which good is food.
    Food,
    /// The rule left an amount that is no amount of dollars.
    Amount(FinalDemandPrincipalId),
    /// A need has no seller with a posted price.
    Price(FinalDemandPrincipalId),
    Carrier {
        household: FinalDemandPrincipalId,
        cause: MaterialStaffingError,
    },
    Arithmetic,
    Audit(ContractError),
}

fn wrong_type(context: StaffingEffectContext<'_>, field: &str, ty: &BslType) -> bool {
    !context
        .types
        .fields
        .get(field)
        .is_some_and(|row| row.kind == FieldKind::Extensive && row.ty == *ty)
}

/// Whether the campaign's declarations have food stamps: all of its fields or none.
fn declared(context: StaffingEffectContext<'_>) -> Result<bool, FoodStampsError> {
    let whole = EVIDENCE.into_iter().chain([COVERED]);
    if whole
        .clone()
        .chain([STAMPS])
        .all(|field| !context.types.fields.contains_key(field))
    {
        return Ok(false);
    }
    if wrong_type(context, STAMPS, &BslType::Real) {
        return Err(FoodStampsError::Field(STAMPS));
    }
    for field in whole {
        if wrong_type(context, field, &BslType::Int) {
            return Err(FoodStampsError::Field(field));
        }
    }
    Ok(true)
}

fn economy(state: &MaterialCircuitState) -> Option<(&MonetaryCircuit, &RecurringEconomy)> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return None;
    };
    economy
        .recurring
        .as_deref()
        .map(|recurring| (&**economy, recurring))
}

/// The program that pays food stamps, and the periods without work past which its rule may leave a person out.
fn program(economy: &MonetaryCircuit) -> Option<(&PublicProgram, usize)> {
    economy
        .financial
        .programs
        .iter()
        .find_map(|program| match program.terms {
            PublicProgramTerms::FoodAid { jobless_periods } => {
                Some((program, usize::from(jobless_periods)))
            }
            _ => None,
        })
}

/// A whole number on a household's node. A new game writes none of them, so one never written is 0.
fn whole_at(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    node: NodeId,
    field: &'static str,
) -> Result<u64, MaterialStaffingError> {
    if graph.node_attribute(node, field).is_err() {
        // The node is resolved and living, so the one refusal left is a field never written.
        return Ok(0);
    }
    material_staffing::read_stock(graph, node, field, &context)
}

/// The dollars on a household's node, rounded down to whole dollars; 0 where none was ever written.
fn dollars_at(
    graph: &impl GraphSubstrate,
    node: NodeId,
    household: FinalDemandPrincipalId,
) -> Result<Currency, FoodStampsError> {
    let Ok(dollars) = graph.node_attribute(node, STAMPS) else {
        return Ok(Currency::from_micro_units(0));
    };
    if !(0.0..=9.0e15).contains(&dollars) {
        return Err(FoodStampsError::Amount(household));
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "checked above to be in the exact range of a real"
    )]
    let whole = dollars.floor() as i128;
    Ok(Currency::from_micro_units(whole * MICROS_A_DOLLAR))
}

/// The claims the rule left for this close, in the order of the accounts. Empty for a campaign without the
/// program or without the fields.
pub(crate) fn claims(
    graph: &impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    opening: &MaterialCircuitState,
) -> Result<Vec<FoodAidClaim>, FoodStampsError> {
    if !declared(context)? || economy(opening).is_none_or(|(e, _)| program(e).is_none()) {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    for household in composition.households() {
        let recipient = household.principal();
        let carrier = |cause| FoodStampsError::Carrier {
            household: recipient,
            cause,
        };
        let node =
            material_staffing::resolve_node(graph, context, household.subject(), "HOUSEHOLD")
                .map_err(carrier)?;
        let due = dollars_at(graph, node, recipient)?;
        if due.micro_units() == 0 {
            continue;
        }
        rows.push(FoodAidClaim {
            recipient,
            covered_persons: whole_at(graph, context, node, COVERED).map_err(carrier)?,
            due,
        });
    }
    rows.sort_unstable_by_key(|row| row.recipient);
    Ok(rows)
}

/// The mean posted price of a good over the household's sellers, each weighed by its share, rounded up.
fn mean_price(rows: &[(u64, Currency)]) -> Option<i128> {
    let mut weights = 0_i128;
    let mut sum = 0_i128;
    for (weight, price) in rows {
        weights = weights.checked_add(i128::from(*weight))?;
        sum = price
            .micro_units()
            .checked_mul(i128::from(*weight))
            .and_then(|part| part.checked_add(sum))?;
    }
    (weights > 0).then(|| (sum + weights - 1) / weights)
}

type Purchase = (FinalDemandPrincipalId, GoodId, UnitId);

/// What each household's needs cost a period, and the part that is food, in micro-units.
fn costs(
    catalog: &MaterialCatalog,
    recurring: &RecurringEconomy,
    food: GoodId,
) -> Result<BTreeMap<FinalDemandPrincipalId, (i128, i128)>, FoodStampsError> {
    let offers: BTreeMap<_, _> = recurring
        .offers
        .iter()
        .map(|offer| {
            (
                (offer.site_id, offer.good_id, offer.unit_id),
                offer.unit_price,
            )
        })
        .collect();
    let mut sellers: BTreeMap<Purchase, Vec<(u64, Currency)>> = BTreeMap::new();
    for row in &recurring.household_purchases {
        let Some(price) = offers.get(&(row.retailer_site_id, row.good_id, row.unit_id)) else {
            continue;
        };
        let weight = catalog
            .market_clearing
            .as_ref()
            .and_then(|market| {
                market
                    .shares_of(row.principal_id, row.good_id, row.unit_id)
                    .iter()
                    .find(|share| share.seller_site_id == row.retailer_site_id)
            })
            .map_or(1, |share| share.weight);
        sellers
            .entry((row.principal_id, row.good_id, row.unit_id))
            .or_default()
            .push((weight, *price));
    }
    let cohorts: BTreeMap<_, _> = recurring
        .households
        .iter()
        .map(|cohort| (cohort.principal_id, cohort))
        .collect();
    let mut costs: BTreeMap<_, (i128, i128)> = BTreeMap::new();
    for need in &catalog.household_needs {
        let Some(cohort) = cohorts.get(&need.principal_id) else {
            continue;
        };
        let count = match need.basis {
            HouseholdNeedBasis::Persons => cohort.persons,
            HouseholdNeedBasis::Households => cohort.households,
        };
        let units = i128::from(count) * i128::from(need.units_per_basis);
        if units == 0 {
            continue;
        }
        let cost = sellers
            .get(&(need.principal_id, need.good_id, need.unit_id))
            .and_then(|rows| mean_price(rows))
            .ok_or(FoodStampsError::Price(need.principal_id))?
            .checked_mul(units)
            .ok_or(FoodStampsError::Arithmetic)?;
        let entry = costs.entry(need.principal_id).or_default();
        entry.0 += cost;
        if need.good_id == food {
            entry.1 += cost;
        }
    }
    Ok(costs)
}

/// What each household was paid in the period, less its tax and without food stamps, in micro-units: wages,
/// public transfers and programs, dividends and interest.
fn incomes(
    transition: &MaterialCircuitTransition,
    stamps: &PublicProgram,
) -> BTreeMap<FinalDemandPrincipalId, i128> {
    let mut incomes: BTreeMap<_, i128> = BTreeMap::new();
    for transfer in &transition.money_transfers {
        if !matches!(
            transfer.purpose,
            MoneyTransferPurpose::WagePayment(_)
                | MoneyTransferPurpose::Cash(
                    CashTransferPurpose::Tax
                        | CashTransferPurpose::PublicTransfer
                        | CashTransferPurpose::OwnershipDistribution
                        | CashTransferPurpose::PublicDebtInterest
                )
        ) {
            continue;
        }
        for post in [&transfer.debit, &transfer.credit] {
            if let MoneyLocation::Cash(AccountId::Household(household)) = post.location {
                *incomes.entry(household).or_default() += post.delta.micro_units();
            }
        }
    }
    for row in &transition.public_programs {
        if row.program == stamps.key {
            *incomes.entry(row.recipient).or_default() -= row.paid.micro_units();
        }
    }
    incomes
}

/// The persons of each household who look for work and were not laid off within the last `limit` periods.
/// Someone jobless since the game opened has no layoff on record, and counts.
fn out_of_work(
    transition: &MaterialCircuitTransition,
    economy: &MonetaryCircuit,
    limit: usize,
) -> Result<BTreeMap<FinalDemandPrincipalId, u64>, FoodStampsError> {
    let mut lately = BTreeMap::new();
    for record in &economy.financial.layoffs {
        let persons: u64 = record.cohorts.iter().take(limit).sum();
        lately.insert(record.member_id, persons);
    }
    let mut jobless: BTreeMap<_, u64> = BTreeMap::new();
    for row in &transition.staffing_members {
        let persons = row
            .closing_reserve
            .saturating_sub(lately.get(&row.member.member_id()).copied().unwrap_or(0));
        let held = jobless.entry(row.member.household_id()).or_default();
        *held = held
            .checked_add(persons)
            .ok_or(FoodStampsError::Arithmetic)?;
    }
    Ok(jobless)
}

/// The counts of each household, in the order of `EVIDENCE`. One that lives outside the counties, or in a world
/// without the program, has its persons and homes and no other.
fn evidence(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    food: Option<GoodId>,
) -> Result<BTreeMap<FinalDemandPrincipalId, [u64; 8]>, FoodStampsError> {
    let Some((economy, recurring)) = economy(&transition.state) else {
        return Ok(BTreeMap::new());
    };
    let mut rows: BTreeMap<_, _> = recurring
        .households
        .iter()
        .map(|cohort| {
            let counts = [cohort.persons, cohort.households, 0, 0, 0, 0, 0, 0];
            (cohort.principal_id, counts)
        })
        .collect();
    let Some((stamps, limit)) = program(economy) else {
        return Ok(rows);
    };
    let costs = costs(catalog, recurring, food.ok_or(FoodStampsError::Food)?)?;
    let incomes = incomes(transition, stamps);
    let jobless = out_of_work(transition, economy, limit)?;
    let children: BTreeMap<_, _> = transition
        .household_lifecycle
        .iter()
        .map(|row| (row.principal_id, row.closing.under_16))
        .collect();
    let dollars = |micros: i128| {
        u64::try_from(micros.max(0) / MICROS_A_DOLLAR).map_err(|_| FoodStampsError::Arithmetic)
    };
    for resident in &transition.state.final_demand_principals {
        if !matches!(resident.location, EconomicLocation::County(_)) {
            continue;
        }
        let id = resident.id;
        let (Some(row), Some(&(needs, food))) = (rows.get_mut(&id), costs.get(&id)) else {
            continue;
        };
        let savings = economy
            .book
            .cash(AccountId::Household(id))
            .map_err(|_| FoodStampsError::Arithmetic)?;
        row[2..].copy_from_slice(&[
            dollars(needs)?,
            dollars(food)?,
            dollars(incomes.get(&id).copied().unwrap_or(0))?,
            dollars(savings.micro_units())?,
            children.get(&id).copied().unwrap_or(0),
            jobless.get(&id).copied().unwrap_or(0),
        ]);
    }
    Ok(rows)
}

/// Write the evidence that changed to each household node, through the executor BSL uses, so that every
/// write has its audit receipt.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
    food: Option<GoodId>,
) -> Result<Vec<AuditReceipt>, FoodStampsError> {
    if !declared(context)? {
        return Ok(Vec::new());
    }
    let evidence = evidence(catalog, transition, food)?;
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for household in composition.households() {
            let principal = household.principal();
            let Some(row) = evidence.get(&principal) else {
                continue;
            };
            let carrier = |cause| FoodStampsError::Carrier {
                household: principal,
                cause,
            };
            let node =
                material_staffing::resolve_node(graph, context, household.subject(), "HOUSEHOLD")
                    .map_err(carrier)?;
            for (field, &count) in EVIDENCE.into_iter().zip(row) {
                if whole_at(graph, context, node, field).map_err(carrier)? == count {
                    continue;
                }
                let write = material_staffing::typed_write(node, field, count).map_err(carrier)?;
                executor
                    .apply_pending_write(&write, graph)
                    .map_err(|error| carrier(error.into()))?;
            }
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(FoodStampsError::Audit)
}

#[cfg(test)]
mod tests {
    use super::mean_price;
    use babylon_kernel::currency::Currency;

    #[test]
    fn a_price_is_the_mean_of_its_sellers_by_their_shares() {
        let at = |micros| Currency::from_micro_units(micros);
        assert_eq!(mean_price(&[(2, at(5)), (1, at(8))]), Some(6));
        assert_eq!(mean_price(&[(1, at(5)), (1, at(6))]), Some(6), "rounded up");
        assert_eq!(mean_price(&[]), None);
        assert_eq!(mean_price(&[(2, at(i128::MAX))]), None);
    }
}
