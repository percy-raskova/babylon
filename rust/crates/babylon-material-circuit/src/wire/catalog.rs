//! Canonical immutable-catalog bytes; the digest travels with every state.

use crate::AdjustmentRule;
use crate::CapacitySupply;
use crate::MaintenanceBinding;
use crate::SiteTurns;
use crate::{
    AidMandate, AidTransport, HouseholdNeed, HouseholdTimeCommitment, HouseholdTimePolicy,
    HouseholdWant, MarketClearingPolicy, MaterialCatalogDefinition, MaterialCircuitError,
    ProcessId, ServiceInputPolicy,
};

/// Canonical domain for one immutable material catalog.
pub const MATERIAL_CATALOG_DOMAIN_BYTES: &[u8] = b"babylon.material-catalog.v2";

pub(super) const CATALOG_SCHEMA_VERSION: u16 = 2;

/// A catalog with a market policy writes this version, then the version it would write without one.
const MARKET_CATALOG_SCHEMA_VERSION: u16 = 6;

/// A market policy with household wants writes this version where 6 is written.
const MARKET_TIERS_CATALOG_SCHEMA_VERSION: u16 = 7;

/// A market policy that plans from spare money writes this version first, then every byte the same
/// catalog writes without it.
const SPARE_MONEY_CATALOG_SCHEMA_VERSION: u16 = 8;

/// A market policy that asks for adjustments writes this version first, then its rules, then every byte the
/// same catalog writes without them.
const ADJUSTMENT_CATALOG_SCHEMA_VERSION: u16 = 9;

/// A catalog with a handling row of more than one unit writes this version right after the domain bytes, then
/// every byte the same catalog writes without it, then a tail with each handling row's units.
const HANDLING_BLOCK_CATALOG_SCHEMA_VERSION: u16 = 10;

/// A catalog with a want at a scale other than 10,000 writes this version right after the domain bytes (after
/// version 10 where both are written), then every byte the same catalog writes without it, then a tail with each
/// want row's scale (after the handling blocks' tail where both are written).
const WANT_SCALE_CATALOG_SCHEMA_VERSION: u16 = 11;

/// A catalog whose market policy holds shares writes this version right after the domain bytes (after versions 10
/// and 11 where those are written), then every byte the same catalog writes without it, then a tail (after the
/// want scales' tail): the count of share rows and each row, then the count of reach rows and each row.
const SHARED_CUSTOM_CATALOG_SCHEMA_VERSION: u16 = 12;

/// A market policy that takes service inputs from the market writes this version right after the domain bytes,
/// before every other version, then every byte the same catalog writes without it. Version 13 is left to rule
/// A5 (plans through the chain), whose draft claims it.
const MARKET_INPUTS_CATALOG_SCHEMA_VERSION: u16 = 14;

/// The six rules of PER-379, each a flag of the market policy. A policy that sets one writes its version
/// right after the domain bytes and after 14, in rising order, before every other version, then every byte the
/// same catalog writes without it.
const FREE_CASH_EQUIPMENT_CATALOG_SCHEMA_VERSION: u16 = 15;
const ANY_MAKER_EQUIPMENT_CATALOG_SCHEMA_VERSION: u16 = 16;
const INPUTS_FOLLOW_LABOUR_CATALOG_SCHEMA_VERSION: u16 = 17;
const EQUIPMENT_PAID_AT_DELIVERY_CATALOG_SCHEMA_VERSION: u16 = 18;
const EQUIPMENT_WITHOUT_CEILING_CATALOG_SCHEMA_VERSION: u16 = 19;
const EQUIPMENT_FROM_SURPLUS_CATALOG_SCHEMA_VERSION: u16 = 20;

/// Public budgets follow receipts (PER-380): a market policy that sets the flag writes this version after the
/// versions of PER-379 and before every other version, then every byte the same catalog writes without it.
const BUDGETS_FOLLOW_RECEIPTS_CATALOG_SCHEMA_VERSION: u16 = 21;

/// An advance on equipment at the order (PER-379): a market policy that sets the flag writes this version after
/// 21 and before every other version, then every byte the same catalog writes without it.
const EQUIPMENT_ADVANCE_CATALOG_SCHEMA_VERSION: u16 = 22;

/// A budget for each need (PER-378): a market policy that sets the flag writes this version after 22 and before
/// every other version, then every byte the same catalog writes without it.
const NEED_BUDGET_CATALOG_SCHEMA_VERSION: u16 = 23;

/// A fund for equipment before the owners are paid (PER-370): a market policy that sets the flag writes this
/// version after 23 and before every other version, then every byte the same catalog writes without it.
const EQUIPMENT_FUND_CATALOG_SCHEMA_VERSION: u16 = 24;

/// Restocking moves to a buyer's other makers (PER-370): a market policy that sets the flag writes this version
/// after 24 and before every other version, then every byte the same catalog writes without it.
const RESTOCK_MOVES_CATALOG_SCHEMA_VERSION: u16 = 25;

/// Public accounts spend their idle cash (PER-380): a market policy that sets the flag writes this version after
/// 25 and before every other version, then every byte the same catalog writes without it.
const IDLE_PUBLIC_CASH_CATALOG_SCHEMA_VERSION: u16 = 26;

/// `restart_reads_every_supplier`: a market policy that sets the flag writes this version after
/// 26 and before every other version, then every byte the same catalog writes without it.
const RESTART_SUPPLIERS_CATALOG_SCHEMA_VERSION: u16 = 27;

/// `restart_prices_unoffered_input_free`: a market policy that sets the flag writes this version after
/// 27 and before every other version, then every byte the same catalog writes without it.
const RESTART_UNOFFERED_CATALOG_SCHEMA_VERSION: u16 = 28;

/// `limits_share_the_margin`: a market policy that sets the flag writes this version after 28 and before every
/// other version, then every byte the same catalog writes without it.
const SHARED_MARGIN_CATALOG_SCHEMA_VERSION: u16 = 30;

/// `owners_put_in_wages`: a market policy that sets the flag writes this version after 30 or 28 and before every
/// other version, then every byte the same catalog writes without it.
const OWNER_WAGES_CATALOG_SCHEMA_VERSION: u16 = 32;

/// `equipment_on_order_at_opening`: a market policy that sets the flag writes this version after 32 and before
/// every other version, then every byte the same catalog writes without it.
const ON_ORDER_AT_OPENING_CATALOG_SCHEMA_VERSION: u16 = 33;

/// `merchants_plan_room`: a market policy that sets the flag writes this version after 33 and before every other
/// version, then every byte the same catalog writes without it.
const PLAN_ROOM_CATALOG_SCHEMA_VERSION: u16 = 34;

/// `merchants_plan_held_back`: a market policy that sets the flag writes this version after 34 and before every
/// other version, then every byte the same catalog writes without it.
const PLAN_HELD_BACK_CATALOG_SCHEMA_VERSION: u16 = 35;

/// `services_follow_hours_worked`: a market policy that sets the flag writes this version after 36 and before
/// every other version, then every byte the same catalog writes without it.
const HOURS_WORKED_CATALOG_SCHEMA_VERSION: u16 = 37;

/// `services_serve_workplaces_first`: a market policy that sets the flag writes this version after 38 and before
/// every other version, then every byte the same catalog writes without it.
const WORKPLACES_FIRST_CATALOG_SCHEMA_VERSION: u16 = 39;

/// `makers_close_the_gap_in_parts` (ADR379): a market policy that sets the flag writes this version after 39 and
/// before every other version, then every byte the same catalog writes without it.
const GAP_IN_PARTS_CATALOG_SCHEMA_VERSION: u16 = 43;

/// `owners_restart_in_part` (ADR380): a market policy that sets the flag writes this version after 43 and before
/// every other version, then every byte the same catalog writes without it.
const RESTART_IN_PART_CATALOG_SCHEMA_VERSION: u16 = 44;

/// `equipment_ordered_ahead`: a market policy that sets the flag writes this version after 35 and before every
/// other version, then every byte the same catalog writes without it.
const AHEAD_CATALOG_SCHEMA_VERSION: u16 = 36;

/// `mechanize_on_reinvest`: a market policy that sets the switch writes this version after every flag version
/// (36 to 44) and before every other version, then every byte the same catalog writes without it, then its
/// mechanization ranges and industries as the very last tail.
const MECHANIZATION_CATALOG_SCHEMA_VERSION: u16 = 40;

/// `employers_move_pay` (ADR323, PF4): a market policy that sets the switch writes this version after 40 where
/// that is written, else after every flag version, and before every other version, then every byte the same
/// catalog writes without it.
const EMPLOYERS_MOVE_PAY_CATALOG_SCHEMA_VERSION: u16 = 41;

/// `public_debt` (ADR362): a market policy that carries the terms writes this version after 41 where that is
/// written, else after every version before it, and before every other version, then every byte the same catalog
/// writes without it, then its terms as the very last tail.
const PUBLIC_DEBT_CATALOG_SCHEMA_VERSION: u16 = 42;

/// `public_grants_cover_shortfalls` (ADR381): a market policy that sets the switch writes this version after 42
/// where that is written, else after every version before it, and before every other version, then every byte
/// the same catalog writes without it.
const GRANTS_COVER_SHORTFALLS_CATALOG_SCHEMA_VERSION: u16 = 45;

/// `payouts_without_period_cap` (ADR381): a market policy that sets the switch writes this version after 45 where
/// that is written, else after every version before it, and before every other version, then every byte the same
/// catalog writes without it.
const PAYOUTS_WITHOUT_CAP_CATALOG_SCHEMA_VERSION: u16 = 46;

/// `equipment_fund_counts_savings` (ADR382): a market policy that sets the switch writes this version after 46 where
/// that is written, else after every version before it, and before every other version, then every byte the same
/// catalog writes without it.
const FUND_COUNTS_SAVINGS_CATALOG_SCHEMA_VERSION: u16 = 47;

/// `households_budget_each_want` (ADR389): a market policy that sets the switch writes this version after 47 where
/// that is written, else after every version before it, and before every other version, then every byte the same
/// catalog writes without it.
const WANT_BUDGET_CATALOG_SCHEMA_VERSION: u16 = 48;

/// `households_limit_each_unit` (ADR407): a market policy that sets the switch writes this version after 48 where
/// that is written, else after every version before it, and before every other version, then every byte the same
/// catalog writes without it.
const UNIT_LIMIT_CATALOG_SCHEMA_VERSION: u16 = 49;

/// `hands_go_where_they_pay` (ADR409): a market policy that sets the switch writes this version after 49 where that is
/// written, else after every version before it, and before every other version, then every byte the same catalog
/// writes without it.
const HANDS_PAY_CATALOG_SCHEMA_VERSION: u16 = 50;

/// `equipment_soonest_maker_first` (PER-388): a market policy that sets the switch writes this version after 50 where that
/// is written, else after every version before it, and before every other version, then every byte the same catalog
/// writes without it.
const SOONEST_MAKER_CATALOG_SCHEMA_VERSION: u16 = 51;

/// `others_only_while_shut` (ADR466 R4): a catalog with an equipment policy that sets it writes this version last of
/// these switches' and before every other version, then every byte the same catalog writes without it, then a tail
/// with the processes of those policies. 52 is the same rule for goods (ADR392 B13).
const OTHERS_ONLY_WHILE_SHUT_CATALOG_SCHEMA_VERSION: u16 = 53;

/// The processes whose equipment policy keeps to its own maker while the way to it is open, in process order.
fn kept_to_own_maker(catalog: &MaterialCatalogDefinition) -> Vec<ProcessId> {
    let CapacitySupply::Rolling(rows) = &catalog.capacity_policy else {
        return Vec::new();
    };
    let crate::RollingProcessSupply::Equipment(equipment) = &rows.processes else {
        return Vec::new();
    };
    equipment
        .investment_policies
        .iter()
        .filter(|policy| policy.others_only_while_shut)
        .map(|policy| policy.process_id)
        .collect()
}

/// `restock_soonest_maker_first` (ADR392 B13): a market policy that sets the switch writes this version after 50 where
/// that is written, else after every version before it, and before every other version, then every byte the same
/// catalog writes without it. 51 is the same rule for machines (ADR466).
const RESTOCK_SOONEST_CATALOG_SCHEMA_VERSION: u16 = 52;

/// `restart_counts_orders_and_idle_machines` (D261225-stopped-plant-counts-orders-could-not): a market policy that
/// sets the switch writes this version after 50 where that is written, else after every version before it, and before
/// every other version, then every byte the same catalog writes without it. 51 to 53 are other rules' (ADR466 and
/// ADR392 B13).
const RESTART_ORDERS_CATALOG_SCHEMA_VERSION: u16 = 54;

/// `hiring_reads_refused_services` (D261225-workplace-refused-service-hires-less): a market policy that sets the
/// switch writes this version after 50 where that is written, else after every version before it, and before every
/// other version, then every byte the same catalog writes without it. 51 to 54 are other rules' (ADR466, ADR392 B13
/// and ADR380 R4).
const REFUSED_SERVICES_CATALOG_SCHEMA_VERSION: u16 = 55;

/// `share_market`: a market policy that carries the terms writes this version after 55 where that is written, else
/// after every version before it, and before every other version, then every byte the same catalog writes without
/// it, then its terms as a tail after the public debt terms. 56 to 60 are other rules'.
const SHARE_MARKET_CATALOG_SCHEMA_VERSION: u16 = 61;

/// The bytes of a market policy's public debt terms, written last where it carries them: the base rate, the step,
/// A catalog naming its trades (ADR322 H2, ADR425) writes this version after the other tail versions.
/// Trades follow every other tail, including any processes kept to their own maker. Version 60 remains
/// reserved for the earlier storing-share rows, which held just a site and its share.
const TRADES_CATALOG_SCHEMA_VERSION: u16 = 63;

/// `growth_out_of_surplus` (ADR463): a market policy that names the terms writes this version after 55 where that is
/// written, else after every version before it, and before every other version, then every byte the same catalog
/// writes without them, then the least yearly return as u32 and the two shares and the usual use as u16 each.
const GROWTH_CATALOG_SCHEMA_VERSION: u16 = 56;

/// `site_turns` (D261230-a-new-site-takes-time): a catalog in which some process builds a site for more machines than it
/// had room for writes this version after 56 where that is written, else after every version before it, and before every
/// other version, then every byte the same catalog writes without them, then the count of processes as u32 and each
/// one's process and turns as u16.
const SITES_CATALOG_SCHEMA_VERSION: u16 = 57;

/// The turns the sites of a catalog's processes take; empty where none builds one.
fn site_turns(catalog: &MaterialCatalogDefinition) -> &[SiteTurns] {
    let CapacitySupply::Rolling(rows) = &catalog.capacity_policy else {
        return &[];
    };
    match &rows.processes {
        crate::RollingProcessSupply::Equipment(content) => &content.site_turns,
        crate::RollingProcessSupply::CapturedNameplate(_) => &[],
    }
}

/// `company_portfolios`: nothing is drawn for a company's machines (ADR421). The version of the
/// catalog's own bytes, where it holds the terms companies choose by.
const COMPANY_RANKING_CATALOG_SCHEMA_VERSION: u16 = 62;

/// A catalog with an input that stops half or none of the work writes this version right after the domain bytes
/// (after the sites' version, before the handling blocks'), then every byte the same catalog writes without it, then
/// a tail before the trades' one with what each input row stops: 1 all, 2 half, 3 none.
const INPUT_STOPS_CATALOG_SCHEMA_VERSION: u16 = 64;

/// The bytes of a market policy's public debt terms, where it carries them: the base rate, the step,
/// the highest rate and the bound's periods as u32; the opening debt as i128; then the count of borrowers as u32 and each
/// borrower's account, its lenders, counted as u32, in order, and whether it passes on what it holds, as one byte.
fn append_public_debt(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.public_debt.as_ref())
    else {
        return Ok(());
    };
    for value in [
        terms.base_rate_bps,
        terms.step_bps,
        terms.highest_rate_bps,
        terms.bound_periods,
    ] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&terms.opening_debt.micro_units().to_be_bytes());
    super::state::try_append_bounded_rows(
        out,
        &terms.borrowers,
        crate::MAX_MATERIAL_CIRCUIT_ROWS,
        |b, borrower| {
            b.extend_from_slice(&borrower.account.as_bytes());
            super::state::append_bounded_rows(
                b,
                &borrower.lenders,
                crate::MAX_MATERIAL_CIRCUIT_ROWS,
                |b, lender| b.extend_from_slice(&lender.as_bytes()),
            )?;
            b.push(u8::from(borrower.passes_on));
            Ok(())
        },
    )
}

/// The bytes of a market policy's mechanization ranges and industries, written last where its switch is set: the
/// count of ranges as u32, then each range's process, hours cut, cost cut and last step, in process order; then the
/// count of industries as u32 and each industry's definition, opening fleet as u64 and unlock share as u16, in
/// definition order.
fn append_mechanization(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    let Some(policy) = catalog
        .market_clearing
        .as_ref()
        .filter(|policy| policy.mechanize_on_reinvest)
    else {
        return Ok(());
    };
    super::state::append_bounded_rows(
        out,
        &policy.mechanization,
        crate::MAX_MATERIAL_CIRCUIT_ROWS,
        |b, row| {
            b.extend_from_slice(&row.process_id.as_bytes());
            b.extend_from_slice(&row.hours_cut_bps.to_be_bytes());
            b.extend_from_slice(&row.cost_cut_bps.to_be_bytes());
            b.extend_from_slice(&row.max_steps.to_be_bytes());
        },
    )?;
    super::state::append_bounded_rows(
        out,
        &policy.mechanization_industries,
        crate::MAX_MATERIAL_CIRCUIT_ROWS,
        |b, row| {
            b.extend_from_slice(&row.definition_id.as_bytes());
            b.extend_from_slice(&row.opening_units.to_be_bytes());
            b.extend_from_slice(&row.unlock_share_bps.to_be_bytes());
        },
    )
}

/// `bills_between_businesses`: a market policy that sets the flag writes this version after 37 and before every
/// other version, then every byte the same catalog writes without it.
const BILLS_CATALOG_SCHEMA_VERSION: u16 = 38;

fn has_shares(catalog: &MaterialCatalogDefinition) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| !policy.household_shares.is_empty())
}

fn append_shares(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    let Some(policy) = &catalog.market_clearing else {
        return Ok(());
    };
    super::state::append_bounded_rows(
        out,
        &policy.household_shares,
        crate::MAX_HOUSEHOLD_NEEDS,
        |b, row| {
            b.extend_from_slice(&row.principal_id.as_bytes());
            b.extend_from_slice(&row.seller_site_id.as_bytes());
            b.extend_from_slice(&row.good_id.as_bytes());
            b.extend_from_slice(&row.unit_id.as_bytes());
            b.extend_from_slice(&row.weight.to_be_bytes());
        },
    )?;
    super::state::append_bounded_rows(
        out,
        &policy.seller_reaches,
        crate::MAX_HOUSEHOLD_NEEDS,
        |b, row| {
            b.extend_from_slice(&row.site_id.as_bytes());
            b.extend_from_slice(&row.good_id.as_bytes());
            b.extend_from_slice(&row.unit_id.as_bytes());
            b.extend_from_slice(&row.opening_reach.to_be_bytes());
        },
    )
}

fn has_scaled_wants(catalog: &MaterialCatalogDefinition) -> bool {
    catalog.market_clearing.as_ref().is_some_and(|policy| {
        policy
            .household_wants
            .iter()
            .any(|row| row.scale_bps != crate::WANT_SCALE_ONE_BPS)
    })
}

fn append_want_scales(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    let rows = catalog
        .market_clearing
        .as_ref()
        .map_or(&[][..], |policy| policy.household_wants.as_slice());
    let count = u32::try_from(rows.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
    out.extend_from_slice(&count.to_be_bytes());
    for row in rows {
        out.extend_from_slice(&row.scale_bps.to_be_bytes());
    }
    Ok(())
}

fn append_adjustments(
    out: &mut Vec<u8>,
    rules: &[AdjustmentRule],
) -> Result<(), MaterialCircuitError> {
    if rules.is_empty() {
        return Ok(());
    }
    out.extend_from_slice(&ADJUSTMENT_CATALOG_SCHEMA_VERSION.to_be_bytes());
    let count = u16::try_from(rules.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
    out.extend_from_slice(&count.to_be_bytes());
    for rule in rules {
        out.push(rule.tag());
        if let AdjustmentRule::OwnerRestart { outlay_periods } = rule {
            out.extend_from_slice(&outlay_periods.to_be_bytes());
        }
    }
    Ok(())
}

fn append_commitment(out: &mut Vec<u8>, row: &HouseholdTimeCommitment) {
    out.push(row.basis as u8);
    out.extend_from_slice(&row.hours_per_basis.to_be_bytes());
}

pub(super) fn append_mandates(
    out: &mut Vec<u8>,
    rows: &[AidMandate],
) -> Result<(), MaterialCircuitError> {
    super::state::append_rows(out, rows, |b, r| {
        b.extend_from_slice(&r.id);
        b.extend_from_slice(&r.source_hash);
        for actor in [r.donor_actor, r.donor_contributor_id, r.recipient_actor] {
            b.extend_from_slice(&actor.to_be_bytes());
        }
        super::accounting::append_account(b, r.payer);
        b.extend_from_slice(&r.donor.as_bytes());
        b.extend_from_slice(&r.recipient.as_bytes());
        b.extend_from_slice(&r.good_id.as_bytes());
        b.extend_from_slice(&r.unit_id.as_bytes());
        b.extend_from_slice(&r.labor_unit_id.as_bytes());
        b.extend_from_slice(&r.hours_per_unit.to_be_bytes());
        b.extend_from_slice(&r.maximum_quantity.to_be_bytes());
        b.extend_from_slice(&r.maximum_cash.micro_units().to_be_bytes());
        b.extend_from_slice(&r.initial_quantity.to_be_bytes());
        b.extend_from_slice(&r.initial_cash.micro_units().to_be_bytes());
        b.extend_from_slice(&[r.food_receiving as u8, r.cash_receiving as u8]);
        match r.transport {
            AidTransport::Local => b.push(1),
            AidTransport::Routed {
                route_id,
                from_node_id,
                to_node_id,
            } => {
                b.push(2);
                b.extend_from_slice(&route_id.as_bytes());
                b.extend_from_slice(&from_node_id.as_bytes());
                b.extend_from_slice(&to_node_id.as_bytes());
            }
        }
    })
}

pub(super) fn append_time_policies(
    out: &mut Vec<u8>,
    rows: &[HouseholdTimePolicy],
) -> Result<(), MaterialCircuitError> {
    if rows.len() > crate::MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::WireLimit);
    }
    let count = u32::try_from(rows.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
    out.extend_from_slice(&count.to_be_bytes());
    for row in rows {
        out.extend_from_slice(&row.principal_id.as_bytes());
        out.extend_from_slice(&row.labor_unit_id.as_bytes());
        out.extend_from_slice(&row.eligible_persons.to_be_bytes());
        out.extend_from_slice(&row.hours_per_eligible_person.to_be_bytes());
        append_commitment(out, &row.protected);
        append_commitment(out, &row.routine_provisioning);
        super::state::append_rows(out, &row.unmet_burdens, |bytes, r| {
            bytes.extend_from_slice(&r.good_id.as_bytes());
            bytes.extend_from_slice(&r.unit_id.as_bytes());
            bytes.extend_from_slice(&r.hours_per_unmet_unit.to_be_bytes());
        })?;
    }
    Ok(())
}

pub(super) fn append_service_inputs(
    out: &mut Vec<u8>,
    rows: &[ServiceInputPolicy],
) -> Result<(), MaterialCircuitError> {
    super::state::append_rows(out, rows, |b, r| {
        b.extend_from_slice(&r.buyer_site_id.as_bytes());
        b.extend_from_slice(&r.provider_site_id.as_bytes());
        b.extend_from_slice(&r.good_id.as_bytes());
        b.extend_from_slice(&r.unit_id.as_bytes());
        b.extend_from_slice(&r.quantity_per_period.to_be_bytes());
        b.extend_from_slice(&r.maximum_purchase.to_be_bytes());
        b.extend_from_slice(&r.cash_floor.micro_units().to_be_bytes());
    })
}

pub(super) fn append_needs(
    out: &mut Vec<u8>,
    rows: &[HouseholdNeed],
) -> Result<(), MaterialCircuitError> {
    super::state::append_bounded_rows(out, rows, crate::MAX_HOUSEHOLD_NEEDS, |b, row| {
        b.extend_from_slice(&row.principal_id.as_bytes());
        b.extend_from_slice(&row.good_id.as_bytes());
        b.extend_from_slice(&row.unit_id.as_bytes());
        b.push(row.basis as u8);
        b.extend_from_slice(&row.units_per_basis.to_be_bytes());
    })
}

fn append_wants(out: &mut Vec<u8>, rows: &[HouseholdWant]) -> Result<(), MaterialCircuitError> {
    super::state::append_bounded_rows(out, rows, crate::MAX_HOUSEHOLD_WANTS, |b, row| {
        b.extend_from_slice(&row.principal_id.as_bytes());
        b.push(row.tier as u8);
        b.extend_from_slice(&row.good_id.as_bytes());
        b.extend_from_slice(&row.unit_id.as_bytes());
        b.push(row.basis as u8);
        b.extend_from_slice(&row.units_per_basis.to_be_bytes());
    })
}

fn append_maintenance(out: &mut Vec<u8>, binding: Option<&MaintenanceBinding>) {
    out.push(u8::from(binding.is_some()));
    if let Some(binding) = binding {
        out.extend_from_slice(&binding.provider_site_id.as_bytes());
        out.extend_from_slice(&binding.consumer_process_id.as_bytes());
        out.extend_from_slice(&binding.spare_good_id.as_bytes());
        out.extend_from_slice(&binding.spare_unit_id.as_bytes());
        out.extend_from_slice(&binding.labor_unit_id.as_bytes());
        out.extend_from_slice(&binding.spare_units_per_job.to_be_bytes());
        out.extend_from_slice(&binding.labor_units_per_job.to_be_bytes());
        out.extend_from_slice(&binding.enabled_batches_per_job.to_be_bytes());
        out.extend_from_slice(&binding.maximum_jobs_per_period.to_be_bytes());
    }
}

fn append_policy(out: &mut Vec<u8>, policy: &CapacitySupply) -> Result<(), MaterialCircuitError> {
    match policy {
        CapacitySupply::FiniteSchedule => out.push(0),
        CapacitySupply::Rolling(rows) => {
            out.push(1);
            match &rows.processes {
                crate::RollingProcessSupply::CapturedNameplate(installed) => {
                    out.push(0);
                    super::state::append_rows(out, installed, |b, r| {
                        b.extend_from_slice(&r.process_id.as_bytes());
                        b.extend_from_slice(&r.site_id.as_bytes());
                        b.extend_from_slice(&r.batches_per_period.to_be_bytes());
                    })?;
                }
                crate::RollingProcessSupply::Equipment(content) => {
                    out.push(1);
                    super::equipment::append_content(out, content)?;
                }
            }
            super::state::append_rows(out, &rows.shared, |b, row| {
                b.extend_from_slice(&row.corridor_id.as_bytes());
                b.extend_from_slice(&row.grams_per_period.to_be_bytes());
            })?;
        }
    }
    Ok(())
}

/// The flags of a market policy that write a version and nothing else, each with its version, in the order they
/// are written.
fn flag_versions(policy: &MarketClearingPolicy) -> [(bool, u16); 25] {
    [
        (
            policy.equipment_from_free_cash,
            FREE_CASH_EQUIPMENT_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_from_any_maker,
            ANY_MAKER_EQUIPMENT_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.inputs_follow_labour,
            INPUTS_FOLLOW_LABOUR_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_paid_at_delivery,
            EQUIPMENT_PAID_AT_DELIVERY_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_without_opening_ceiling,
            EQUIPMENT_WITHOUT_CEILING_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_from_realized_surplus,
            EQUIPMENT_FROM_SURPLUS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.public_budgets_follow_receipts,
            BUDGETS_FOLLOW_RECEIPTS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_advance_at_order,
            EQUIPMENT_ADVANCE_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.households_budget_each_need,
            NEED_BUDGET_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_fund_before_payout,
            EQUIPMENT_FUND_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.restock_moves_to_other_makers,
            RESTOCK_MOVES_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.public_budgets_spend_idle_cash,
            IDLE_PUBLIC_CASH_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.restart_reads_every_supplier,
            RESTART_SUPPLIERS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.restart_prices_unoffered_input_free,
            RESTART_UNOFFERED_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.limits_share_the_margin,
            SHARED_MARGIN_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.owners_put_in_wages,
            OWNER_WAGES_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_on_order_at_opening,
            ON_ORDER_AT_OPENING_CATALOG_SCHEMA_VERSION,
        ),
        (policy.merchants_plan_room, PLAN_ROOM_CATALOG_SCHEMA_VERSION),
        (
            policy.merchants_plan_held_back,
            PLAN_HELD_BACK_CATALOG_SCHEMA_VERSION,
        ),
        (policy.equipment_ordered_ahead, AHEAD_CATALOG_SCHEMA_VERSION),
        (
            policy.services_follow_hours_worked,
            HOURS_WORKED_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.bills_between_businesses,
            BILLS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.services_serve_workplaces_first,
            WORKPLACES_FIRST_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.makers_close_the_gap_in_parts,
            GAP_IN_PARTS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.owners_restart_in_part,
            RESTART_IN_PART_CATALOG_SCHEMA_VERSION,
        ),
    ]
}

/// The versions of the rules a catalog names after `flag_versions`, each with whether its policy asks for the rule, in
/// the order they are written.
fn rule_versions(policy: &MarketClearingPolicy) -> [(bool, u16); 14] {
    [
        (
            policy.mechanize_on_reinvest,
            MECHANIZATION_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.employers_move_pay,
            EMPLOYERS_MOVE_PAY_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.public_debt.is_some(),
            PUBLIC_DEBT_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.public_grants_cover_shortfalls,
            GRANTS_COVER_SHORTFALLS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.payouts_without_period_cap,
            PAYOUTS_WITHOUT_CAP_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_fund_counts_savings,
            FUND_COUNTS_SAVINGS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.households_budget_each_want,
            WANT_BUDGET_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.households_limit_each_unit,
            UNIT_LIMIT_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.hands_go_where_they_pay,
            HANDS_PAY_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.equipment_soonest_maker_first,
            SOONEST_MAKER_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.restock_soonest_maker_first,
            RESTOCK_SOONEST_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.restart_counts_orders_and_idle_machines,
            RESTART_ORDERS_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.hiring_reads_refused_services,
            REFUSED_SERVICES_CATALOG_SCHEMA_VERSION,
        ),
        (
            policy.share_market.is_some(),
            SHARE_MARKET_CATALOG_SCHEMA_VERSION,
        ),
    ]
}

/// Canonical bytes for one validated catalog.
///
/// # Errors
/// Returns the first row-bound refusal.
/// The versions of the tails written right after the domain bytes: handling blocks (10), want scales (11), then
/// shares of custom (12) and trades (63). Each says whether its tail follows the body.
fn append_tail_versions(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> (bool, bool, bool) {
    if catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.service_inputs_from_the_market)
    {
        out.extend_from_slice(&MARKET_INPUTS_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    if let Some(policy) = &catalog.market_clearing {
        for (asked, version) in flag_versions(policy) {
            if asked {
                out.extend_from_slice(&version.to_be_bytes());
            }
        }
        for (asked, version) in rule_versions(policy) {
            if asked {
                out.extend_from_slice(&version.to_be_bytes());
            }
        }
    }
    if !kept_to_own_maker(catalog).is_empty() {
        out.extend_from_slice(&OTHERS_ONLY_WHILE_SHUT_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    if catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.growth_out_of_surplus.is_some())
    {
        out.extend_from_slice(&GROWTH_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    if !site_turns(catalog).is_empty() {
        out.extend_from_slice(&SITES_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    if has_soft_inputs(catalog) {
        out.extend_from_slice(&INPUT_STOPS_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    let blocks = catalog
        .handling_coefficients
        .iter()
        .any(|row| row.units != 1);
    if blocks {
        out.extend_from_slice(&HANDLING_BLOCK_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    let scales = has_scaled_wants(catalog);
    if scales {
        out.extend_from_slice(&WANT_SCALE_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    let shares = has_shares(catalog);
    if shares {
        out.extend_from_slice(&SHARED_CUSTOM_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    if !catalog.trades.is_empty() {
        out.extend_from_slice(&TRADES_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    (blocks, scales, shares)
}

pub(crate) fn bytes(catalog: &MaterialCatalogDefinition) -> Result<Vec<u8>, MaterialCircuitError> {
    let mut out = Vec::new();
    out.extend_from_slice(MATERIAL_CATALOG_DOMAIN_BYTES);
    out.push(0);
    let (blocks, scales, shares) = append_tail_versions(&mut out, catalog);
    if let Some(policy) = &catalog.market_clearing {
        append_adjustments(&mut out, &policy.adjustments)?;
    }
    if catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.plans_from_spare_money)
    {
        out.extend_from_slice(&SPARE_MONEY_CATALOG_SCHEMA_VERSION.to_be_bytes());
    }
    let version = match catalog.company_portfolios {
        Some(_) => COMPANY_RANKING_CATALOG_SCHEMA_VERSION,
        None if catalog.company_payouts.is_empty() => CATALOG_SCHEMA_VERSION,
        None => 3,
    };
    if let Some(policy) = &catalog.market_clearing {
        let market = if policy.household_wants.is_empty() {
            MARKET_CATALOG_SCHEMA_VERSION
        } else {
            MARKET_TIERS_CATALOG_SCHEMA_VERSION
        };
        out.extend_from_slice(&market.to_be_bytes());
    }
    out.extend_from_slice(&version.to_be_bytes());
    append_policy(&mut out, &catalog.capacity_policy)?;
    super::state::append_site_nodes(&mut out, &catalog.site_logistics_nodes)?;
    super::state::append_process_outputs(&mut out, &catalog.process_outputs)?;
    super::state::append_input_coefficients(&mut out, &catalog.input_coefficients)?;
    super::state::append_labor_coefficients(&mut out, &catalog.labor_coefficients)?;
    super::services::append_commodities(&mut out, &catalog.commodities)?;
    super::state::append_supplier_routes(&mut out, &catalog.supplier_routes)?;
    super::state::append_route_stages(&mut out, &catalog.route_stages)?;
    super::state::append_merchants(&mut out, &catalog.merchants)?;
    super::state::append_handling_coefficients(&mut out, &catalog.handling_coefficients)?;
    append_maintenance(&mut out, catalog.maintenance_binding.as_ref());
    append_mandates(&mut out, &catalog.aid_mandates)?;
    append_time_policies(&mut out, &catalog.household_time_policy)?;
    append_service_inputs(&mut out, &catalog.service_inputs)?;
    append_needs(&mut out, &catalog.household_needs)?;
    if !catalog.company_payouts.is_empty() {
        let count = u32::try_from(catalog.company_payouts.len())
            .map_err(|_| MaterialCircuitError::WireLimit)?;
        out.extend_from_slice(&count.to_be_bytes());
        for company in &catalog.company_payouts {
            out.extend_from_slice(&company.company.as_bytes());
            out.extend_from_slice(&company.earnings_bps.to_be_bytes());
            let count =
                u32::try_from(company.claims.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
            out.extend_from_slice(&count.to_be_bytes());
            for &(owner, weight) in &company.claims {
                super::accounting::append_account(&mut out, owner);
                out.extend_from_slice(&weight.to_be_bytes());
            }
        }
    }
    if let Some(policy) = &catalog.company_portfolios {
        out.extend_from_slice(&policy.money_cost_ppm.to_be_bytes());
    }
    if let Some(policy) = &catalog.market_clearing {
        let count = u32::try_from(policy.paying_order.len())
            .map_err(|_| MaterialCircuitError::WireLimit)?;
        out.extend_from_slice(&count.to_be_bytes());
        for (good, unit) in &policy.paying_order {
            out.extend_from_slice(&good.as_bytes());
            out.extend_from_slice(&unit.as_bytes());
        }
        if !policy.household_wants.is_empty() {
            append_wants(&mut out, &policy.household_wants)?;
        }
    }
    append_tails(&mut out, catalog, (blocks, scales, shares))?;
    Ok(out)
}

/// The tails after the body, in order: handling blocks, want scales and shares where their versions were written,
/// then mechanization ranges, public debt terms, the share market's terms, processes kept to their own maker and
/// finally trades.
fn append_tails(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
    (blocks, scales, shares): (bool, bool, bool),
) -> Result<(), MaterialCircuitError> {
    if blocks {
        let count = u32::try_from(catalog.handling_coefficients.len())
            .map_err(|_| MaterialCircuitError::WireLimit)?;
        out.extend_from_slice(&count.to_be_bytes());
        for row in &catalog.handling_coefficients {
            out.extend_from_slice(&row.units.to_be_bytes());
        }
    }
    if scales {
        append_want_scales(out, catalog)?;
    }
    if shares {
        append_shares(out, catalog)?;
    }
    append_mechanization(out, catalog)?;
    append_public_debt(out, catalog)?;
    if let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.share_market.as_ref())
    {
        super::share_market::append_terms(out, terms)?;
    }
    let kept = kept_to_own_maker(catalog);
    if !kept.is_empty() {
        super::state::append_bounded_rows(
            out,
            &kept,
            crate::MAX_MATERIAL_CIRCUIT_ROWS,
            |b, process| {
                b.extend_from_slice(&process.as_bytes());
            },
        )?;
    }
    if let Some(terms) = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.growth_out_of_surplus)
    {
        out.extend_from_slice(&terms.least_yearly_return_bps.to_be_bytes());
        out.extend_from_slice(&terms.most_let_go_bps.to_be_bytes());
        out.extend_from_slice(&terms.most_added_bps.to_be_bytes());
        out.extend_from_slice(&terms.usual_use_bps.to_be_bytes());
    }
    let sites = site_turns(catalog);
    if !sites.is_empty() {
        super::state::append_rows(out, sites, |b, row| {
            b.extend_from_slice(&row.process_id.as_bytes());
            b.extend_from_slice(&row.turns.to_be_bytes());
        })?;
    }
    if has_soft_inputs(catalog) {
        super::state::append_bounded_rows(
            out,
            &catalog.input_coefficients,
            crate::MAX_INPUT_COEFFICIENTS,
            |b, row| b.push(row.stops as u8),
        )?;
    }
    if !catalog.trades.is_empty() {
        append_trades(out, catalog)?;
    }
    append_hours_without_a_home(out, catalog)
}

/// Whether some input stops less than all the work of its process.
fn has_soft_inputs(catalog: &MaterialCatalogDefinition) -> bool {
    catalog
        .input_coefficients
        .iter()
        .any(|row| row.stops != crate::InputStop::All)
}

/// The count of trades and, for each trade, whether it makes value in the accounts, its share (zero
/// if absent), whether it sells a service, its pay by part and its workplaces. Each list starts with
/// its count as u32.
fn append_trades(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    super::state::try_append_bounded_rows(
        out,
        &catalog.trades,
        crate::MAX_MATERIAL_CIRCUIT_ROWS,
        |bytes, trade| {
            bytes.push(u8::from(trade.making_bps.is_some()));
            bytes.extend_from_slice(&trade.making_bps.unwrap_or(0).to_be_bytes());
            bytes.push(u8::from(trade.sells_a_service));
            super::state::append_rows(bytes, &trade.pay, |b, pay| {
                b.extend_from_slice(&pay.to_be_bytes());
            })?;
            super::state::append_rows(bytes, &trade.sites, |b, site| {
                b.extend_from_slice(&site.as_bytes());
            })
        },
    )
}

/// The hours a household without a home loses (ADR432), of the groups that lose any: nothing where none does.
fn append_hours_without_a_home(
    out: &mut Vec<u8>,
    catalog: &MaterialCatalogDefinition,
) -> Result<(), MaterialCircuitError> {
    let rows: Vec<_> = catalog
        .household_time_policy
        .iter()
        .filter(|row| row.hours_without_a_home > 0)
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    out.extend_from_slice(b"hours-without-a-home/v1");
    let count = u32::try_from(rows.len()).map_err(|_| MaterialCircuitError::WireLimit)?;
    out.extend_from_slice(&count.to_be_bytes());
    for row in rows {
        out.extend_from_slice(&row.principal_id.as_bytes());
        out.extend_from_slice(&row.hours_without_a_home.to_be_bytes());
    }
    Ok(())
}
