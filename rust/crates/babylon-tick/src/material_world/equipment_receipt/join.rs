//! Evidence joins use present physical and monetary rows, never inferred absent state.
use super::Currency;
use super::EquipmentWearReceipt;
use super::InstallationReceipt;
use super::InvestmentReceipt;
use super::MaterialWorldError;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdvanceReturnReceipt, DeliveryPaymentReceipt, IncomeReceipt,
    MemberLaborUseReceipt, MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt, OrderId,
    OutboundOrderId, ProductionReceipt, SiteId, EQUIPMENT_ADVANCE_PARTS,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;
type Result<T> = StdResult<T, MaterialWorldError>;
type Work = BTreeMap<SiteId, (u64, Currency)>;
fn add(rows: &mut Work, site: SiteId, hours: u64, wages: Currency) -> Result<()> {
    let value = rows
        .entry(site)
        .or_insert((0, Currency::from_micro_units(0)));
    value.0 = value.0.checked_add(hours).ok_or(MaterialWorldError::Wire)?;
    value.1 = value
        .1
        .checked_add(wages)
        .map_err(|_| MaterialWorldError::Wire)?;
    Ok(())
}
pub(crate) fn validate_installation(
    rows: &[InstallationReceipt],
    members: &[MemberLaborUseReceipt],
    income: &[IncomeReceipt],
) -> Result<()> {
    let mut installed = Work::new();
    let mut attended = Work::new();
    for row in rows {
        add(
            &mut installed,
            row.site_id,
            row.used_hours,
            row.wages_capitalized,
        )?;
    }
    for row in members {
        add(
            &mut attended,
            row.site_id,
            row.installation_hours,
            row.installation_wages,
        )?;
    }
    installed.retain(|_, r| r.0 != 0 || r.1.micro_units() != 0);
    attended.retain(|_, r| r.0 != 0 || r.1.micro_units() != 0);
    if installed != attended {
        return Err(MaterialWorldError::Wire);
    }
    for row in income {
        let actual = if let AccountId::Site(site) = row.account {
            installed
                .get(&site)
                .map_or(Currency::from_micro_units(0), |r| r.1)
        } else {
            Currency::from_micro_units(0)
        };
        if row.statement.installation_labor_capitalized != actual {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}
/// Every cohort's period of age (ADR371): a process that produced moves its rows' cost into its output, its
/// cohorts aging by no fewer batches than it produced, and the site books that cost as wear carried into output; a process that produced
/// nothing moves its rows' cost to the site's unused service expense, which holds at least that.
pub(crate) fn validate_wear(
    rows: &[EquipmentWearReceipt],
    production: &[ProductionReceipt],
    income: &[IncomeReceipt],
) -> Result<()> {
    let production: BTreeMap<_, _> = production
        .iter()
        .map(|r| ((r.site_id, r.process_id), r.produced_batches))
        .collect();
    let mut aged = BTreeMap::new();
    let mut running = Work::new();
    let mut idle = Work::new();
    for row in rows {
        let key = (row.site_id, row.process_id);
        let n = aged.entry(key).or_insert(0_u64);
        *n = n
            .checked_add(row.aged_batches)
            .ok_or(MaterialWorldError::Wire)?;
        let book = if production.get(&key).copied().unwrap_or(0) > 0 {
            &mut running
        } else {
            &mut idle
        };
        add(book, row.site_id, 0, row.transferred)?;
    }
    if aged
        .iter()
        .any(|(k, &age)| production.get(k).copied().unwrap_or(0) > age)
    {
        return Err(MaterialWorldError::Wire);
    }
    let zero = Currency::from_micro_units(0);
    for row in income {
        let (worn, unused) = if let AccountId::Site(site) = row.account {
            (
                running.get(&site).map_or(zero, |r| r.1),
                idle.get(&site).map_or(zero, |r| r.1),
            )
        } else {
            (zero, zero)
        };
        if row.statement.equipment_wear_capitalized != worn
            || row.statement.unused_service_expense < unused
        {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}
/// The identity of the principal that records the advance on an order.
fn record_of(order: OrderId) -> OrderId {
    babylon_material_circuit::equipment_advance_order_id(order)
}

/// When the money of an equipment order leaves its buyer's cash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EquipmentPayment {
    /// Reserved whole when the order is placed: the rule of every catalog before equipment paid at delivery.
    AtOrder,
    /// Funded when a maker sends, with an advance to the maker at the order where the catalog asks for one.
    AtDelivery,
    /// A reader without the catalog: either, each held to its own rule.
    Either,
}

fn postings(m: &MoneyTransferReceipt, from: MoneyLocation, to: MoneyLocation) -> Option<i128> {
    let amount = m.credit.delta.micro_units();
    (m.debit.location == from
        && m.credit.location == to
        && amount > 0
        && m.debit.delta.micro_units() == -amount)
        .then_some(amount)
}

/// The advance on one order: reserved from its buyer and settled to its maker in the same close, the same
/// whole amount a unit, and no more a unit than one part in `EQUIPMENT_ADVANCE_PARTS` of the price.
fn advance_is_lawful(
    row: &InvestmentReceipt,
    reserved: &MoneyTransferReceipt,
    settled: Option<&&MoneyTransferReceipt>,
) -> bool {
    let record = OutboundOrderId::Delivery(record_of(row.order_id));
    let Some(amount) = postings(
        reserved,
        MoneyLocation::Cash(AccountId::Site(row.site_id)),
        MoneyLocation::PurchaseReserve(record),
    ) else {
        return false;
    };
    let units = i128::from(row.admitted_units);
    let whole = units > 0 && amount % units == 0;
    let a_unit = if whole { amount / units } else { 0 };
    whole
        && a_unit <= row.unit_price.micro_units() / EQUIPMENT_ADVANCE_PARTS
        && settled.and_then(|m| {
            postings(
                m,
                MoneyLocation::PurchaseReserve(record),
                MoneyLocation::Cash(AccountId::Site(row.supplier_site_id)),
            )
        }) == Some(amount)
}

/// A funding in the close its order was placed: between the order's parties, and its price with its advance
/// is the order's price, the advance being the one reserved at the order (nothing where none was).
fn funding_is_the_order_s(
    row: &InvestmentReceipt,
    paid: &DeliveryPaymentReceipt,
    advance: Option<&MoneyTransferReceipt>,
) -> bool {
    let units = i128::from(row.admitted_units);
    let advanced = advance.map_or(0, |m| m.credit.delta.micro_units());
    (paid.buyer_site_id, paid.maker_site_id) == (row.site_id, row.supplier_site_id)
        && paid.funded_units <= row.admitted_units
        && units > 0
        && paid.advance_per_unit.micro_units().checked_mul(units) == Some(advanced)
        && paid
            .unit_price
            .micro_units()
            .checked_add(paid.advance_per_unit.micro_units())
            == Some(row.unit_price.micro_units())
}

/// The settlements that pay a maker the advance on an order placed in this period, by the advance's own
/// identity and the maker: money a maker receives for goods it has not yet sold.
pub(crate) fn advances(rows: &[InvestmentReceipt]) -> BTreeSet<(OutboundOrderId, SiteId)> {
    rows.iter()
        .filter(|row| row.admitted_units > 0)
        .map(|row| {
            (
                OutboundOrderId::Delivery(record_of(row.order_id)),
                row.supplier_site_id,
            )
        })
        .collect()
}

/// Adds to the settlements no sale explains those of the advances makers paid back in the period, each by the
/// identity of its return and the buyer paid. A row's money is its units at its advance of one: reserved
/// from the maker's cash under that identity and settled from it to the buyer, in as many postings as the
/// close made.
///
/// # Errors
/// `Wire` for a row where no advance is paid, two rows of one order, or money that is not the row's.
pub(crate) fn with_returns(
    advances: Option<BTreeSet<(OutboundOrderId, SiteId)>>,
    rows: &[AdjustmentReceipt],
    money: &[MoneyTransferReceipt],
) -> Result<Option<BTreeSet<(OutboundOrderId, SiteId)>>> {
    let mut returns = rows
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::AdvanceReturn(r) => Some(r),
            _ => None,
        })
        .peekable();
    let Some(mut explained) = advances else {
        return if returns.peek().is_none() {
            Ok(None)
        } else {
            Err(MaterialWorldError::Wire)
        };
    };
    let return_id = |r: &AdvanceReturnReceipt| {
        OutboundOrderId::Delivery(babylon_material_circuit::equipment_advance_return_order_id(
            r.order_id, r.period,
        ))
    };
    let of_order = money_of(&returns.clone().map(return_id).collect(), money);
    for r in returns {
        let id = return_id(r);
        let expected = r
            .advance_per_unit
            .micro_units()
            .checked_mul(i128::from(r.units))
            .ok_or(MaterialWorldError::Arithmetic)?;
        let reserve = MoneyLocation::PurchaseReserve(id);
        let (mut reserved, mut settled) = (0_i128, 0_i128);
        for m in of_order.get(&id).into_iter().flatten() {
            let (sum, from, to) = match m.purpose {
                MoneyTransferPurpose::PurchaseReservation(of) if of == id => (
                    &mut reserved,
                    MoneyLocation::Cash(AccountId::Site(r.maker_site_id)),
                    reserve,
                ),
                MoneyTransferPurpose::DeliverySettlement(of) if of == id => (
                    &mut settled,
                    reserve,
                    MoneyLocation::Cash(AccountId::Site(r.buyer_site_id)),
                ),
                _ => continue,
            };
            let amount = m.credit.delta.micro_units();
            if (m.debit.location, m.credit.location) != (from, to)
                || amount <= 0
                || m.debit.delta.micro_units() != -amount
            {
                return Err(MaterialWorldError::Wire);
            }
            *sum = sum
                .checked_add(amount)
                .ok_or(MaterialWorldError::Arithmetic)?;
        }
        if (reserved, settled) != (expected, expected) || !explained.insert((id, r.buyer_site_id)) {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(Some(explained))
}

/// The money rows that move under these principals, by principal, each in the order of the period's rows: read
/// once, since the equipment rows and the money rows are both many.
fn money_of<'a>(
    principals: &BTreeSet<OutboundOrderId>,
    money: &'a [MoneyTransferReceipt],
) -> BTreeMap<OutboundOrderId, Vec<&'a MoneyTransferReceipt>> {
    let mut of_order: BTreeMap<OutboundOrderId, Vec<&MoneyTransferReceipt>> = BTreeMap::new();
    if principals.is_empty() {
        return of_order;
    }
    for row in money {
        let (MoneyTransferPurpose::PurchaseReservation(id)
        | MoneyTransferPurpose::PurchaseRefund(id)
        | MoneyTransferPurpose::DeliverySettlement(id)) = row.purpose
        else {
            continue;
        };
        if principals.contains(&id) {
            of_order.entry(id).or_default().push(row);
        }
    }
    of_order
}

/// The fundings of equipment paid at delivery, by order. A row's money is exact: its buyer reserved its
/// funded units at its price under the order's own principal, in as many postings as the close made, and
/// the money of the units not sent went back to the buyer. More may go back in the same close only as whole
/// units, for units lost on the way.
///
/// # Errors
/// `Wire` for a row where equipment is paid at the order, two rows of one order, or money that is not the
/// row's.
fn fundings<'a>(
    rows: &'a [AdjustmentReceipt],
    money: &[MoneyTransferReceipt],
    payment: EquipmentPayment,
) -> Result<BTreeMap<OrderId, &'a DeliveryPaymentReceipt>> {
    let mut funded = BTreeMap::new();
    let payments = rows.iter().filter_map(|row| match row {
        AdjustmentReceipt::DeliveryPayment(r) => Some(r),
        _ => None,
    });
    let of_order = money_of(
        &payments
            .clone()
            .map(|r| OutboundOrderId::Delivery(r.order_id))
            .collect(),
        money,
    );
    for r in payments {
        if payment == EquipmentPayment::AtOrder || funded.insert(r.order_id, r).is_some() {
            return Err(MaterialWorldError::Wire);
        }
        let id = OutboundOrderId::Delivery(r.order_id);
        let reserve = MoneyLocation::PurchaseReserve(id);
        let buyer = MoneyLocation::Cash(AccountId::Site(r.buyer_site_id));
        let (mut reserved, mut refunded) = (0_i128, 0_i128);
        for m in of_order.get(&id).into_iter().flatten() {
            let (sum, from, to) = match m.purpose {
                MoneyTransferPurpose::PurchaseReservation(of) if of == id => {
                    (&mut reserved, buyer, reserve)
                }
                MoneyTransferPurpose::PurchaseRefund(of) if of == id => {
                    (&mut refunded, reserve, buyer)
                }
                _ => continue,
            };
            let amount = postings(m, from, to).ok_or(MaterialWorldError::Wire)?;
            *sum = sum
                .checked_add(amount)
                .ok_or(MaterialWorldError::Arithmetic)?;
        }
        let price = r.unit_price.micro_units();
        let of_units = |units: u64| {
            price
                .checked_mul(i128::from(units))
                .ok_or(MaterialWorldError::Arithmetic)
        };
        let unsent = r
            .funded_units
            .checked_sub(r.sent_units)
            .ok_or(MaterialWorldError::Wire)?;
        let beyond = refunded
            .checked_sub(of_units(unsent)?)
            .ok_or(MaterialWorldError::Arithmetic)?;
        if price <= 0 || reserved != of_units(r.funded_units)? || beyond < 0 || beyond % price != 0
        {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(funded)
}

/// The money of the period's equipment orders. Paid at the order, an order's whole price is reserved from
/// its buyer when it is placed. Paid at delivery, an order's principal holds money only as the receipt of
/// its funding says: the units funded at the price of one, which with the advance of a unit is the order's
/// price; and an advance, where one was paid, is reserved and settled whole and is the receipt's.
///
/// # Errors
/// `Wire` for an order whose money is not as its payment rule says, or a funding `fundings` refuses.
pub(crate) fn validate_investment(
    rows: &[InvestmentReceipt],
    adjustments: &[AdjustmentReceipt],
    money: &[MoneyTransferReceipt],
    payment: EquipmentPayment,
) -> Result<()> {
    let funded = fundings(adjustments, money, payment)?;
    let principals: BTreeSet<_> = rows.iter().map(|r| r.order_id).collect();
    let records: BTreeSet<_> = if payment == EquipmentPayment::AtOrder {
        BTreeSet::new()
    } else {
        rows.iter().map(|r| record_of(r.order_id)).collect()
    };
    let mut reservations = BTreeMap::new();
    let mut settlements = BTreeMap::new();
    for m in money {
        let repeated = match m.purpose {
            MoneyTransferPurpose::PurchaseReservation(OutboundOrderId::Delivery(id))
                if principals.contains(&id) || records.contains(&id) =>
            {
                reservations.insert(id, m).is_some()
            }
            MoneyTransferPurpose::DeliverySettlement(OutboundOrderId::Delivery(id))
                if records.contains(&id) =>
            {
                settlements.insert(id, m).is_some()
            }
            _ => false,
        };
        if repeated {
            return Err(MaterialWorldError::Wire);
        }
    }
    for r in rows {
        let amount = r
            .unit_price
            .micro_units()
            .checked_mul(i128::from(r.admitted_units))
            .ok_or(MaterialWorldError::Wire)?;
        let record = record_of(r.order_id);
        let advance = reservations.get(&record);
        if amount == 0 {
            if reservations.contains_key(&r.order_id) || advance.is_some() {
                return Err(MaterialWorldError::Wire);
            }
            continue;
        }
        let reserved = reservations.get(&r.order_id).and_then(|m| {
            postings(
                m,
                MoneyLocation::Cash(AccountId::Site(r.site_id)),
                MoneyLocation::PurchaseReserve(OutboundOrderId::Delivery(r.order_id)),
            )
        });
        let funding = funded.get(&r.order_id);
        let at_order = reserved == Some(amount) && advance.is_none() && funding.is_none();
        // Paid at delivery, the order's own principal holds what the receipt of its funding says, if any.
        let at_delivery = reservations.contains_key(&r.order_id) == funding.is_some()
            && funding.is_none_or(|paid| funding_is_the_order_s(r, paid, advance.copied()))
            && advance.is_none_or(|m| advance_is_lawful(r, m, settlements.get(&record)));
        let lawful = match payment {
            EquipmentPayment::AtOrder => at_order,
            EquipmentPayment::AtDelivery => at_delivery,
            EquipmentPayment::Either => at_order || at_delivery,
        };
        if !lawful {
            return Err(MaterialWorldError::Wire);
        }
    }
    Ok(())
}
