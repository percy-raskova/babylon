//! What the adjustment rules did at a close, in receipt format 23: one family of one width, each row a kind,
//! its period and its fields, padded with zeros. The rows keep the order in which the rules acted.
use super::monetary_receipt;
use super::{MaterialWorldError, ReceiptCursor};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdvanceReturnReceipt, BillEvent, BillReceipt,
    DeliveryPaymentReceipt, FinalDemandPrincipalId, GoodId, GoodsOfferReceipt, HiringBoundReceipt,
    HiringLimit, JailReceipt, MoneyUse, MoneyUseReceipt, OrderId, OwnerSpareReceipt,
    PlaceMoveReceipt, ProcessId, PublicAccountId, PublicDebtEvent, PublicDebtReceipt,
    RestartReceipt, RestartTest, RestingPriceReceipt, RestingPriceToCostReceipt,
    RestockSizingReceipt, SiteId, StaffingMemberId, StaffingMemberReceipt, StaffingPoolId,
    StopHold, StopReceipt, UnitId, WentWithoutReceipt,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialWorldError>;

/// The fields of the widest kind, a move between places: five identities, the persons and the age.
const FIELD_BYTES: usize = 5 * 32 + 8 + 2;
/// One adjustment row: its kind, its period and its fields padded to the widest kind.
pub const ADJUSTMENT_BYTES: usize = 1 + 8 + FIELD_BYTES;
/// The adjustment rows of one period: every workplace may have a bound, a stop, a rest, a raise, a restart
/// and an offer, and people move between places beside them.
pub const MAX_ADJUSTMENTS_PER_PERIOD: usize =
    4 * babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS;

fn period_of(row: &AdjustmentReceipt) -> u64 {
    match row {
        AdjustmentReceipt::HiringBound(r) => r.period,
        AdjustmentReceipt::PlaceMove(r) => r.period,
        AdjustmentReceipt::Stop(r) => r.period,
        AdjustmentReceipt::RestingPrice(r) => r.period,
        AdjustmentReceipt::RestingPriceToCost(r) => r.period,
        AdjustmentReceipt::Restart(r) => r.period,
        AdjustmentReceipt::OwnerSpare(r) => r.period,
        AdjustmentReceipt::GoodsOffer(r) => r.period,
        AdjustmentReceipt::AdvanceReturn(r) => r.period,
        AdjustmentReceipt::DeliveryPayment(r) => r.period,
        AdjustmentReceipt::RestockSizing(r) => r.period,
        AdjustmentReceipt::Bill(r) => r.period,
        AdjustmentReceipt::PublicDebt(r) => r.period,
        AdjustmentReceipt::MoneyUse(r) => r.period,
        AdjustmentReceipt::Jail(r) => r.period,
        AdjustmentReceipt::WentWithout(r) => r.period,
    }
}

/// A row's own rule: its period, and what its kind cannot say. A bound on hiring is of the period that
/// opens; every other kind is of the period that closed.
fn rule(row: &AdjustmentReceipt, tick: u64) -> Result<()> {
    let period = if matches!(row, AdjustmentReceipt::HiringBound(_)) {
        tick.checked_add(1)
    } else {
        Some(tick)
    };
    let lawful = match row {
        AdjustmentReceipt::HiringBound(r) => r.bound_hours <= r.asked_hours,
        AdjustmentReceipt::PlaceMove(r) => {
            r.persons > 0 && (r.host_pool, r.host_member) != (r.from_pool, r.from_member)
        }
        // What a sizing row says of its procurement receipt and of the stored row is the reader's to hold.
        AdjustmentReceipt::Stop(_)
        | AdjustmentReceipt::OwnerSpare(_)
        | AdjustmentReceipt::RestockSizing(_) => true,
        AdjustmentReceipt::RestingPrice(r) => r.price.micro_units() > 0,
        AdjustmentReceipt::RestingPriceToCost(r) => r.old.micro_units() > 0 && r.raised > r.old,
        AdjustmentReceipt::Restart(r) => {
            r.money.micro_units() >= 0 && r.batch_cost.micro_units() >= 0
        }
        AdjustmentReceipt::GoodsOffer(r) => r.sold <= r.offered,
        AdjustmentReceipt::AdvanceReturn(r) => {
            r.units > 0
                && r.advance_per_unit.micro_units() > 0
                && r.maker_site_id != r.buyer_site_id
        }
        AdjustmentReceipt::DeliveryPayment(r) => {
            r.funded_units > 0
                && r.sent_units <= r.funded_units
                && r.unit_price.micro_units() > 0
                && r.advance_per_unit.micro_units() >= 0
                && r.maker_site_id != r.buyer_site_id
        }
        AdjustmentReceipt::Bill(r) => r.amount.micro_units() > 0 && r.creditor != r.debtor,
        AdjustmentReceipt::PublicDebt(r) => r.amount.micro_units() > 0,
        AdjustmentReceipt::MoneyUse(r) => r.valid(),
        AdjustmentReceipt::Jail(r) => {
            r.taken.max(r.home) > 0 && r.looking.saturating_add(r.idle) <= r.taken
        }
        AdjustmentReceipt::WentWithout(r) => r.units > 0,
    };
    if lawful && Some(period_of(row)) == period {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

/// The fields of a claim's event: a bill's maker and buyer, a public account and its bond's holder.
fn claim_fields(row: &AdjustmentReceipt) -> Option<([[u8; 32]; 2], u8, Currency)> {
    match row {
        AdjustmentReceipt::Bill(r) => Some((
            [r.creditor.as_bytes(), r.debtor.as_bytes()],
            r.event.tag(),
            r.amount,
        )),
        AdjustmentReceipt::PublicDebt(r) => Some((
            [r.account.as_bytes(), r.holder.as_bytes()],
            r.event.tag(),
            r.amount,
        )),
        _ => None,
    }
}

/// A claim's event between two parties: the parties, the event's tag and the amount (bills, public debt).
fn put_claim(out: &mut Vec<u8>, parties: [[u8; 32]; 2], tag: u8, amount: Currency) {
    for party in parties {
        out.extend_from_slice(&party);
    }
    out.push(tag);
    put_money(out, amount);
}

fn put_money(out: &mut Vec<u8>, amount: Currency) {
    out.extend_from_slice(&amount.micro_units().to_be_bytes());
}

fn put_account(out: &mut Vec<u8>, account: AccountId) {
    let (tag, id) = monetary_receipt::account_parts(account);
    out.push(tag);
    out.extend_from_slice(&id);
}

fn put_product(out: &mut Vec<u8>, site: SiteId, good: GoodId, unit: UnitId) {
    out.extend_from_slice(&site.as_bytes());
    out.extend_from_slice(&good.as_bytes());
    out.extend_from_slice(&unit.as_bytes());
}

/// What a business did with its money: its process and workplace, the use, the rates it compared and its sizes.
fn put_money_use(out: &mut Vec<u8>, r: &MoneyUseReceipt) {
    out.extend_from_slice(&r.process_id.as_bytes());
    out.extend_from_slice(&r.site_id.as_bytes());
    out.push(r.chosen.tag());
    out.extend_from_slice(&r.machine_yearly_bps.to_be_bytes());
    out.push(u8::from(r.step_yearly_bps.is_some()));
    out.extend_from_slice(&r.step_yearly_bps.unwrap_or(0).to_be_bytes());
    out.extend_from_slice(&r.least_yearly_bps.to_be_bytes());
    out.extend_from_slice(&r.size_before.to_be_bytes());
    out.extend_from_slice(&r.size_after.to_be_bytes());
}

fn put_jail(out: &mut Vec<u8>, row: &JailReceipt) {
    out.extend_from_slice(&row.principal_id.as_bytes());
    for persons in [row.taken, row.looking, row.idle, row.home] {
        out.extend_from_slice(&persons.to_be_bytes());
    }
}

fn put_went_without(out: &mut Vec<u8>, r: &WentWithoutReceipt) {
    out.extend_from_slice(&r.process_id.as_bytes());
    put_product(out, r.site_id, r.good_id, r.unit_id);
    out.extend_from_slice(&r.units.to_be_bytes());
}

fn put_restock_sizing(out: &mut Vec<u8>, r: &RestockSizingReceipt) {
    out.extend_from_slice(&r.order_id.as_bytes());
    for quantity in [r.target_stock, r.maximum_purchase, r.moved_ask] {
        out.extend_from_slice(&quantity.to_be_bytes());
    }
}

fn put_fields(row: &AdjustmentReceipt, out: &mut Vec<u8>) {
    if let Some((parties, tag, amount)) = claim_fields(row) {
        put_claim(out, parties, tag, amount);
    }
    match row {
        AdjustmentReceipt::HiringBound(r) => {
            out.extend_from_slice(&r.site_id.as_bytes());
            out.extend_from_slice(&r.unit_id.as_bytes());
            out.extend_from_slice(&r.asked_hours.to_be_bytes());
            out.extend_from_slice(&r.bound_hours.to_be_bytes());
            out.push(match r.limit {
                HiringLimit::None => 0,
                HiringLimit::Capacity => 1,
                HiringLimit::Inputs => 2,
                HiringLimit::Money => 3,
                HiringLimit::Other => 4,
            });
        }
        AdjustmentReceipt::PlaceMove(r) => {
            out.extend_from_slice(&r.host_pool.as_bytes());
            out.extend_from_slice(&r.host_member.as_bytes());
            out.extend_from_slice(&r.from_pool.as_bytes());
            out.extend_from_slice(&r.from_member.as_bytes());
            out.extend_from_slice(&r.household_id.as_bytes());
            out.extend_from_slice(&r.persons.to_be_bytes());
            out.push(u8::from(r.covered_age.is_some()));
            out.push(r.covered_age.unwrap_or(0));
        }
        AdjustmentReceipt::Stop(r) => {
            out.extend_from_slice(&r.site_id.as_bytes());
            out.push(u8::from(r.could_not_pay));
            out.push(match r.hold {
                StopHold::Free => 0,
                StopHold::Held => 1,
            });
            out.push(u8::from(r.limit.is_some()));
            out.extend_from_slice(&r.limit.unwrap_or(0).to_be_bytes());
        }
        AdjustmentReceipt::RestingPrice(r) => {
            put_product(out, r.site_id, r.good_id, r.unit_id);
            put_money(out, r.price);
        }
        AdjustmentReceipt::RestingPriceToCost(r) => {
            put_product(out, r.site_id, r.good_id, r.unit_id);
            put_money(out, r.old);
            put_money(out, r.raised);
        }
        AdjustmentReceipt::Restart(r) => {
            out.extend_from_slice(&r.site_id.as_bytes());
            out.push(match r.test {
                RestartTest::NotTested => 0,
                RestartTest::Failed => 1,
                RestartTest::NoBuyer => 2,
                RestartTest::Restarted => 3,
                RestartTest::WithoutCash => 4,
            });
            out.push(u8::from(r.inputs_short));
            match r.owner {
                Some(owner) => put_account(out, owner),
                None => out.extend_from_slice(&[0; 33]),
            }
            put_money(out, r.money);
            put_money(out, r.batch_cost);
            out.extend_from_slice(&r.turned.to_be_bytes());
        }
        AdjustmentReceipt::OwnerSpare(r) => {
            put_account(out, r.owner);
            put_money(out, r.spare);
        }
        AdjustmentReceipt::GoodsOffer(r) => {
            put_product(out, r.site_id, r.good_id, r.unit_id);
            for quantity in [r.offered, r.sold, r.kept, r.planned_gain] {
                out.extend_from_slice(&quantity.to_be_bytes());
            }
        }
        AdjustmentReceipt::AdvanceReturn(r) => {
            out.extend_from_slice(&r.order_id.as_bytes());
            out.extend_from_slice(&r.maker_site_id.as_bytes());
            out.extend_from_slice(&r.buyer_site_id.as_bytes());
            out.extend_from_slice(&r.units.to_be_bytes());
            put_money(out, r.advance_per_unit);
        }
        AdjustmentReceipt::DeliveryPayment(r) => {
            out.extend_from_slice(&r.order_id.as_bytes());
            out.extend_from_slice(&r.maker_site_id.as_bytes());
            out.extend_from_slice(&r.buyer_site_id.as_bytes());
            out.extend_from_slice(&r.funded_units.to_be_bytes());
            out.extend_from_slice(&r.sent_units.to_be_bytes());
            put_money(out, r.unit_price);
            put_money(out, r.advance_per_unit);
        }
        AdjustmentReceipt::RestockSizing(r) => put_restock_sizing(out, r),
        AdjustmentReceipt::MoneyUse(r) => put_money_use(out, r),
        AdjustmentReceipt::WentWithout(r) => put_went_without(out, r),
        // Written by `claim_fields` before the match.
        AdjustmentReceipt::Bill(_) | AdjustmentReceipt::PublicDebt(_) => {}
        AdjustmentReceipt::Jail(r) => put_jail(out, r),
    }
}

const fn kind(row: &AdjustmentReceipt) -> u8 {
    match row {
        AdjustmentReceipt::HiringBound(_) => 1,
        AdjustmentReceipt::PlaceMove(_) => 2,
        AdjustmentReceipt::Stop(_) => 3,
        AdjustmentReceipt::RestingPrice(_) => 4,
        AdjustmentReceipt::RestingPriceToCost(_) => 5,
        AdjustmentReceipt::Restart(_) => 6,
        AdjustmentReceipt::OwnerSpare(_) => 7,
        AdjustmentReceipt::GoodsOffer(_) => 8,
        AdjustmentReceipt::AdvanceReturn(_) => 9,
        AdjustmentReceipt::DeliveryPayment(_) => 10,
        AdjustmentReceipt::RestockSizing(_) => 11,
        AdjustmentReceipt::Bill(_) => 12,
        AdjustmentReceipt::PublicDebt(_) => 13,
        AdjustmentReceipt::MoneyUse(_) => 14,
        AdjustmentReceipt::Jail(_) => 15,
        AdjustmentReceipt::WentWithout(_) => 16,
    }
}

/// Write the adjustment rows, in the order given.
///
/// # Errors
/// `Wire` for a row its own rule refuses or of another period.
pub(super) fn encode(rows: &[AdjustmentReceipt], tick: u64, out: &mut Vec<u8>) -> Result<()> {
    for row in rows {
        rule(row, tick)?;
        let start = out.len();
        out.push(kind(row));
        out.extend_from_slice(&period_of(row).to_be_bytes());
        put_fields(row, out);
        out.resize(start + ADJUSTMENT_BYTES, 0);
    }
    Ok(())
}

fn money(cursor: &mut ReceiptCursor<'_>) -> Result<Currency> {
    Ok(Currency::from_micro_units(i128::from_be_bytes(
        cursor.take()?,
    )))
}

fn flag(cursor: &mut ReceiptCursor<'_>) -> Result<bool> {
    match cursor.take()? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(MaterialWorldError::Wire),
    }
}

fn account(cursor: &mut ReceiptCursor<'_>) -> Result<AccountId> {
    let [tag] = cursor.take()?;
    monetary_receipt::account(tag, cursor.take()?)
}

fn optional<T: Default + PartialEq>(present: bool, value: T) -> Result<Option<T>> {
    if present {
        Ok(Some(value))
    } else if value == T::default() {
        Ok(None)
    } else {
        Err(MaterialWorldError::Wire)
    }
}

fn hiring_bound(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    Ok(AdjustmentReceipt::HiringBound(HiringBoundReceipt {
        period,
        site_id: SiteId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        asked_hours: cursor.u64()?,
        bound_hours: cursor.u64()?,
        limit: match cursor.take()? {
            [0] => HiringLimit::None,
            [1] => HiringLimit::Capacity,
            [2] => HiringLimit::Inputs,
            [3] => HiringLimit::Money,
            [4] => HiringLimit::Other,
            _ => return Err(MaterialWorldError::Wire),
        },
    }))
}

fn place_move(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    let host_pool = StaffingPoolId::from_bytes(cursor.take()?);
    let host_member = StaffingMemberId::from_bytes(cursor.take()?);
    let from_pool = StaffingPoolId::from_bytes(cursor.take()?);
    let from_member = StaffingMemberId::from_bytes(cursor.take()?);
    let household_id = FinalDemandPrincipalId::from_bytes(cursor.take()?);
    let persons = cursor.u64()?;
    let covered = flag(cursor)?;
    let [age] = cursor.take()?;
    Ok(AdjustmentReceipt::PlaceMove(PlaceMoveReceipt {
        period,
        host_pool,
        host_member,
        from_pool,
        from_member,
        household_id,
        persons,
        covered_age: optional(covered, age)?,
    }))
}

fn stop(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    let site_id = SiteId::from_bytes(cursor.take()?);
    let could_not_pay = flag(cursor)?;
    let hold = if flag(cursor)? {
        StopHold::Held
    } else {
        StopHold::Free
    };
    let limited = flag(cursor)?;
    Ok(AdjustmentReceipt::Stop(StopReceipt {
        period,
        site_id,
        could_not_pay,
        hold,
        limit: optional(limited, cursor.u64()?)?,
    }))
}

fn restart(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    let site_id = SiteId::from_bytes(cursor.take()?);
    let test = match cursor.take()? {
        [0] => RestartTest::NotTested,
        [1] => RestartTest::Failed,
        [2] => RestartTest::NoBuyer,
        [3] => RestartTest::Restarted,
        [4] => RestartTest::WithoutCash,
        _ => return Err(MaterialWorldError::Wire),
    };
    let inputs_short = flag(cursor)?;
    let [tag] = cursor.take()?;
    let id: [u8; 32] = cursor.take()?;
    let owner = if tag == 0 {
        if id != [0; 32] {
            return Err(MaterialWorldError::Wire);
        }
        None
    } else {
        Some(monetary_receipt::account(tag, id)?)
    };
    Ok(AdjustmentReceipt::Restart(RestartReceipt {
        period,
        site_id,
        test,
        inputs_short,
        owner,
        money: money(cursor)?,
        batch_cost: money(cursor)?,
        turned: cursor.u64()?,
    }))
}

fn product(cursor: &mut ReceiptCursor<'_>) -> Result<(SiteId, GoodId, UnitId)> {
    Ok((
        SiteId::from_bytes(cursor.take()?),
        GoodId::from_bytes(cursor.take()?),
        UnitId::from_bytes(cursor.take()?),
    ))
}

fn priced(cursor: &mut ReceiptCursor<'_>, period: u64, tag: u8) -> Result<AdjustmentReceipt> {
    let (site_id, good_id, unit_id) = product(cursor)?;
    Ok(match tag {
        4 => AdjustmentReceipt::RestingPrice(RestingPriceReceipt {
            period,
            site_id,
            good_id,
            unit_id,
            price: money(cursor)?,
        }),
        5 => AdjustmentReceipt::RestingPriceToCost(RestingPriceToCostReceipt {
            period,
            site_id,
            good_id,
            unit_id,
            old: money(cursor)?,
            raised: money(cursor)?,
        }),
        _ => AdjustmentReceipt::GoodsOffer(GoodsOfferReceipt {
            period,
            site_id,
            good_id,
            unit_id,
            offered: cursor.u64()?,
            sold: cursor.u64()?,
            kept: cursor.u64()?,
            planned_gain: cursor.u64()?,
        }),
    })
}

fn money_use(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    Ok(AdjustmentReceipt::MoneyUse(MoneyUseReceipt {
        period,
        process_id: ProcessId::from_bytes(cursor.take()?),
        site_id: SiteId::from_bytes(cursor.take()?),
        chosen: {
            let [tag] = cursor.take()?;
            MoneyUse::of_tag(tag).ok_or(MaterialWorldError::Wire)?
        },
        machine_yearly_bps: i64::from_be_bytes(cursor.take()?),
        step_yearly_bps: {
            let present = flag(cursor)?;
            optional(present, i64::from_be_bytes(cursor.take()?))?
        },
        least_yearly_bps: u32::from_be_bytes(cursor.take()?),
        size_before: cursor.u64()?,
        size_after: cursor.u64()?,
    }))
}

fn jail(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    Ok(AdjustmentReceipt::Jail(JailReceipt {
        period,
        principal_id: FinalDemandPrincipalId::from_bytes(cursor.take()?),
        taken: cursor.u64()?,
        looking: cursor.u64()?,
        idle: cursor.u64()?,
        home: cursor.u64()?,
    }))
}

fn went_without(cursor: &mut ReceiptCursor<'_>, period: u64) -> Result<AdjustmentReceipt> {
    Ok(AdjustmentReceipt::WentWithout(WentWithoutReceipt {
        period,
        process_id: ProcessId::from_bytes(cursor.take()?),
        site_id: SiteId::from_bytes(cursor.take()?),
        good_id: GoodId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        units: cursor.u64()?,
    }))
}

/// Read one adjustment row.
///
/// # Errors
/// `Wire` for truncation, an unknown kind or tag, a pad byte that is not zero, a row its own rule refuses or
/// of another period.
pub(super) fn decode(cursor: &mut ReceiptCursor<'_>, tick: u64) -> Result<AdjustmentReceipt> {
    let end = cursor
        .position
        .checked_add(ADJUSTMENT_BYTES)
        .ok_or(MaterialWorldError::Wire)?;
    let [tag] = cursor.take()?;
    let period = cursor.u64()?;
    let row = match tag {
        1 => hiring_bound(cursor, period)?,
        2 => place_move(cursor, period)?,
        3 => stop(cursor, period)?,
        4 | 5 | 8 => priced(cursor, period, tag)?,
        6 => restart(cursor, period)?,
        7 => AdjustmentReceipt::OwnerSpare(OwnerSpareReceipt {
            period,
            owner: account(cursor)?,
            spare: money(cursor)?,
        }),
        9 => AdjustmentReceipt::AdvanceReturn(AdvanceReturnReceipt {
            period,
            order_id: OrderId::from_bytes(cursor.take()?),
            maker_site_id: SiteId::from_bytes(cursor.take()?),
            buyer_site_id: SiteId::from_bytes(cursor.take()?),
            units: cursor.u64()?,
            advance_per_unit: money(cursor)?,
        }),
        10 => AdjustmentReceipt::DeliveryPayment(DeliveryPaymentReceipt {
            period,
            order_id: OrderId::from_bytes(cursor.take()?),
            maker_site_id: SiteId::from_bytes(cursor.take()?),
            buyer_site_id: SiteId::from_bytes(cursor.take()?),
            funded_units: cursor.u64()?,
            sent_units: cursor.u64()?,
            unit_price: money(cursor)?,
            advance_per_unit: money(cursor)?,
        }),
        11 => AdjustmentReceipt::RestockSizing(RestockSizingReceipt {
            period,
            order_id: OrderId::from_bytes(cursor.take()?),
            target_stock: cursor.u64()?,
            maximum_purchase: cursor.u64()?,
            moved_ask: cursor.u64()?,
        }),
        12 => AdjustmentReceipt::Bill(BillReceipt {
            period,
            creditor: SiteId::from_bytes(cursor.take()?),
            debtor: SiteId::from_bytes(cursor.take()?),
            event: {
                let [tag] = cursor.take()?;
                BillEvent::of_tag(tag).ok_or(MaterialWorldError::Wire)?
            },
            amount: money(cursor)?,
        }),
        13 => AdjustmentReceipt::PublicDebt(PublicDebtReceipt {
            period,
            account: PublicAccountId::from_bytes(cursor.take()?),
            holder: SiteId::from_bytes(cursor.take()?),
            event: {
                let [tag] = cursor.take()?;
                PublicDebtEvent::of_tag(tag).ok_or(MaterialWorldError::Wire)?
            },
            amount: money(cursor)?,
        }),
        14 => money_use(cursor, period)?,
        15 => jail(cursor, period)?,
        16 => went_without(cursor, period)?,
        _ => return Err(MaterialWorldError::Wire),
    };
    let pad = cursor
        .bytes
        .get(cursor.position..end)
        .ok_or(MaterialWorldError::Wire)?;
    if pad.iter().any(|&byte| byte != 0) {
        return Err(MaterialWorldError::Wire);
    }
    cursor.position = end;
    rule(&row, tick)?;
    Ok(row)
}

/// The persons each member's place gave to other places and took from them, from the period's moves.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PlaceMoves {
    left: BTreeMap<(StaffingPoolId, StaffingMemberId), u64>,
    arrived: BTreeMap<(StaffingPoolId, StaffingMemberId), u64>,
}

impl PlaceMoves {
    /// Sum the moves of one period's adjustment rows.
    ///
    /// # Errors
    /// `Arithmetic` where a sum passes `u64`.
    pub fn new(rows: &[AdjustmentReceipt]) -> Result<Self> {
        let mut moves = Self::default();
        for row in rows {
            let AdjustmentReceipt::PlaceMove(r) = row else {
                continue;
            };
            for (book, key) in [
                (&mut moves.left, (r.from_pool, r.from_member)),
                (&mut moves.arrived, (r.host_pool, r.host_member)),
            ] {
                let sum = book.entry(key).or_default();
                *sum = sum
                    .checked_add(r.persons)
                    .ok_or(MaterialWorldError::Arithmetic)?;
            }
        }
        Ok(moves)
    }

    /// Whether the period moved nobody.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    /// The persons who left this member's people looking for work for another place.
    #[must_use]
    pub fn left(&self, pool: StaffingPoolId, member: StaffingMemberId) -> u64 {
        self.left.get(&(pool, member)).copied().unwrap_or(0)
    }

    /// The persons who came to work at this member's place from another.
    #[must_use]
    pub fn arrived(&self, pool: StaffingPoolId, member: StaffingMemberId) -> u64 {
        self.arrived.get(&(pool, member)).copied().unwrap_or(0)
    }

    /// Where one member's people ended: its receipt's closing counts, less those who left its people looking
    /// for work, plus those who came to work with it. The pair is (employed, looking).
    ///
    /// # Errors
    /// `Wire` where more left than the receipt closed with looking for work; `Arithmetic` on overflow.
    pub fn closing(&self, receipt: &StaffingMemberReceipt) -> Result<(u64, u64)> {
        let key = (receipt.pool_id, receipt.member.member_id());
        let employed = receipt
            .closing_employed
            .checked_add(self.arrived(key.0, key.1))
            .ok_or(MaterialWorldError::Arithmetic)?;
        let looking = receipt
            .closing_reserve
            .checked_sub(self.left(key.0, key.1))
            .ok_or(MaterialWorldError::Wire)?;
        Ok((employed, looking))
    }
}

/// The family against the period's member receipts: every move names two members of the period, nobody
/// leaves a member's people looking for work who was not there, and a workplace has one stop row at most.
///
/// # Errors
/// `Wire` for a move of a member the period does not have, more persons moved than were looking, or two stop
/// rows of one workplace.
pub(super) fn validate(
    rows: &[AdjustmentReceipt],
    members: &[StaffingMemberReceipt],
) -> Result<()> {
    let moves = PlaceMoves::new(rows)?;
    let mut named: BTreeSet<_> = moves.left.keys().chain(moves.arrived.keys()).collect();
    for receipt in members {
        named.remove(&(receipt.pool_id, receipt.member.member_id()));
        moves.closing(receipt)?;
    }
    if !named.is_empty() {
        return Err(MaterialWorldError::Wire);
    }
    let mut stopped = BTreeSet::new();
    for row in rows {
        if let AdjustmentReceipt::Stop(r) = row {
            if !stopped.insert(r.site_id) {
                return Err(MaterialWorldError::Wire);
            }
        }
    }
    Ok(())
}

/// One seller's product: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

/// The prices that rested at the close and those raised to cost, by product: what a held price may do.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Rests {
    rested: BTreeMap<Product, Currency>,
    raised: BTreeMap<Product, (Currency, Currency)>,
}

impl Rests {
    /// Read the rests and the raises of one period's adjustment rows.
    ///
    /// # Errors
    /// `Wire` for two rests or two raises of one product, or a raise of a product that did not rest.
    pub(super) fn new(rows: &[AdjustmentReceipt]) -> Result<Self> {
        let mut rests = Self::default();
        for row in rows {
            let repeated = match row {
                AdjustmentReceipt::RestingPrice(r) => rests
                    .rested
                    .insert((r.site_id, r.good_id, r.unit_id), r.price)
                    .is_some(),
                AdjustmentReceipt::RestingPriceToCost(r) => rests
                    .raised
                    .insert((r.site_id, r.good_id, r.unit_id), (r.old, r.raised))
                    .is_some(),
                _ => false,
            };
            if repeated {
                return Err(MaterialWorldError::Wire);
            }
        }
        if rests
            .raised
            .keys()
            .any(|product| !rests.rested.contains_key(product))
        {
            return Err(MaterialWorldError::Wire);
        }
        Ok(rests)
    }

    /// Whether a held price of this product, from `old` to `next`, is a resting seller's: it rested at
    /// `old`, and it stayed there unless a raise to cost names `next`.
    pub(super) fn explains(&self, product: Product, old: Currency, next: Currency) -> bool {
        self.rested.get(&product) == Some(&old)
            && self
                .raised
                .get(&product)
                .map_or(next == old, |&(from, to)| from == old && to == next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_kind() -> Vec<AdjustmentReceipt> {
        let site_id = SiteId::from_bytes([1; 32]);
        let good_id = GoodId::from_bytes([2; 32]);
        let unit_id = UnitId::from_bytes([3; 32]);
        vec![
            AdjustmentReceipt::HiringBound(HiringBoundReceipt {
                period: 6,
                site_id,
                unit_id,
                asked_hours: 400,
                bound_hours: 320,
                limit: HiringLimit::Money,
            }),
            AdjustmentReceipt::PlaceMove(PlaceMoveReceipt {
                period: 5,
                host_pool: StaffingPoolId::from_bytes([4; 32]),
                host_member: StaffingMemberId::from_bytes([5; 32]),
                from_pool: StaffingPoolId::from_bytes([6; 32]),
                from_member: StaffingMemberId::from_bytes([7; 32]),
                household_id: FinalDemandPrincipalId::from_bytes([8; 32]),
                persons: 3,
                covered_age: Some(0),
            }),
            AdjustmentReceipt::Stop(StopReceipt {
                period: 5,
                site_id,
                could_not_pay: true,
                hold: StopHold::Held,
                limit: Some(0),
            }),
            AdjustmentReceipt::RestingPrice(RestingPriceReceipt {
                period: 5,
                site_id,
                good_id,
                unit_id,
                price: Currency::from_micro_units(4_000_000),
            }),
            AdjustmentReceipt::RestingPriceToCost(RestingPriceToCostReceipt {
                period: 5,
                site_id,
                good_id,
                unit_id,
                old: Currency::from_micro_units(4_000_000),
                raised: Currency::from_micro_units(5_500_000),
            }),
            AdjustmentReceipt::Restart(RestartReceipt {
                period: 5,
                site_id,
                test: RestartTest::Restarted,
                inputs_short: true,
                owner: Some(AccountId::Site(SiteId::from_bytes([9; 32]))),
                money: Currency::from_micro_units(70_000_000),
                batch_cost: Currency::from_micro_units(35_000_000),
                turned: 2,
            }),
            AdjustmentReceipt::Restart(RestartReceipt {
                period: 5,
                site_id,
                test: RestartTest::NotTested,
                inputs_short: false,
                owner: None,
                money: Currency::from_micro_units(0),
                batch_cost: Currency::from_micro_units(0),
                turned: 0,
            }),
            AdjustmentReceipt::Restart(RestartReceipt {
                period: 5,
                site_id,
                test: RestartTest::WithoutCash,
                inputs_short: false,
                owner: Some(AccountId::Site(SiteId::from_bytes([9; 32]))),
                money: Currency::from_micro_units(48_000_000),
                batch_cost: Currency::from_micro_units(12_000_000),
                turned: 7,
            }),
            AdjustmentReceipt::OwnerSpare(OwnerSpareReceipt {
                period: 5,
                owner: AccountId::Site(SiteId::from_bytes([9; 32])),
                spare: Currency::from_micro_units(-12),
            }),
            AdjustmentReceipt::GoodsOffer(GoodsOfferReceipt {
                period: 5,
                site_id,
                good_id,
                unit_id,
                offered: 90,
                sold: 60,
                kept: 10,
                planned_gain: 4,
            }),
            advance_return_row(site_id),
            public_debt_row(),
            money_use_row(),
            jail_row(),
            went_without_row(3),
        ]
    }

    fn advance_return_row(site_id: SiteId) -> AdjustmentReceipt {
        AdjustmentReceipt::AdvanceReturn(AdvanceReturnReceipt {
            period: 5,
            order_id: OrderId::from_bytes([10; 32]),
            maker_site_id: site_id,
            buyer_site_id: SiteId::from_bytes([11; 32]),
            units: 3,
            advance_per_unit: Currency::from_micro_units(50),
        })
    }

    fn jail_row() -> AdjustmentReceipt {
        AdjustmentReceipt::Jail(JailReceipt {
            period: 5,
            principal_id: FinalDemandPrincipalId::from_bytes([15; 32]),
            taken: 7,
            looking: 2,
            idle: 1,
            home: 3,
        })
    }

    fn public_debt_row() -> AdjustmentReceipt {
        AdjustmentReceipt::PublicDebt(PublicDebtReceipt {
            period: 5,
            account: PublicAccountId::from_bytes([12; 32]),
            holder: SiteId::from_bytes([13; 32]),
            event: PublicDebtEvent::Overdue,
            amount: Currency::from_micro_units(77),
        })
    }

    fn went_without_row(units: u64) -> AdjustmentReceipt {
        AdjustmentReceipt::WentWithout(WentWithoutReceipt {
            period: 5,
            process_id: ProcessId::from_bytes([12; 32]),
            site_id: SiteId::from_bytes([1; 32]),
            good_id: GoodId::from_bytes([14; 32]),
            unit_id: UnitId::from_bytes([15; 32]),
            units,
        })
    }

    #[test]
    fn a_workplace_that_went_without_nothing_has_no_row() {
        assert_eq!(
            encode(&[went_without_row(0)], 5, &mut Vec::new()),
            Err(MaterialWorldError::Wire)
        );
        assert_eq!(encode(&[went_without_row(1)], 5, &mut Vec::new()), Ok(()));
        assert_eq!(
            encode(&[went_without_row(1)], 6, &mut Vec::new()),
            Err(MaterialWorldError::Wire)
        );
    }

    fn money_use_row() -> AdjustmentReceipt {
        AdjustmentReceipt::MoneyUse(MoneyUseReceipt {
            period: 5,
            process_id: ProcessId::from_bytes([12; 32]),
            site_id: SiteId::from_bytes([1; 32]),
            chosen: MoneyUse::Grow,
            machine_yearly_bps: 1_400,
            step_yearly_bps: Some(-900),
            least_yearly_bps: 1_000,
            size_before: 200,
            size_after: 202,
        })
    }

    fn member(pool: u8, id: u8, employed: u64, looking: u64) -> StaffingMemberReceipt {
        use babylon_material_circuit::StaffingMemberBinding;
        StaffingMemberReceipt {
            period: 5,
            pool_id: StaffingPoolId::from_bytes([pool; 32]),
            site_id: SiteId::from_bytes([1; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            member: StaffingMemberBinding::from_living_force(
                StaffingMemberId::from_bytes([id; 32]),
                FinalDemandPrincipalId::from_bytes([8; 32]),
                "county:26163".parse().expect("a county"),
                employed + looking,
            ),
            hours_per_person: 40,
            opening_employed: employed,
            opening_reserve: looking,
            hires: 0,
            separations: 0,
            closing_employed: employed,
            closing_reserve: looking,
            next_opening_hours: employed * 40,
        }
    }

    #[test]
    fn every_kind_round_trips_in_one_width_and_keeps_its_order() {
        let rows = every_kind();
        let mut bytes = Vec::new();
        encode(&rows, 5, &mut bytes).expect("the rows encode");
        assert_eq!(ADJUSTMENT_BYTES, 179);
        assert_eq!(bytes.len(), rows.len() * ADJUSTMENT_BYTES);
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        let decoded: Vec<_> = rows
            .iter()
            .map(|_| decode(&mut cursor, 5).expect("the row decodes"))
            .collect();
        assert_eq!(decoded, rows);
        assert_eq!(cursor.position, bytes.len());
    }

    #[test]
    fn a_row_with_a_dirty_pad_an_unknown_kind_or_another_period_is_refused() {
        let rows = every_kind();
        let mut bytes = Vec::new();
        encode(&rows[..1], 5, &mut bytes).expect("the row encodes");
        for (at, value) in [(ADJUSTMENT_BYTES - 1, 1), (0, 11), (0, 0), (89, 5)] {
            let mut wrong = bytes.clone();
            wrong[at] = value;
            let mut cursor = ReceiptCursor {
                bytes: &wrong,
                position: 0,
            };
            assert_eq!(decode(&mut cursor, 5), Err(MaterialWorldError::Wire));
        }
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(decode(&mut cursor, 6), Err(MaterialWorldError::Wire));
        assert_eq!(
            encode(&rows[..1], 6, &mut Vec::new()),
            Err(MaterialWorldError::Wire)
        );
    }

    #[test]
    fn a_move_of_nobody_or_within_one_member_is_refused() {
        let AdjustmentReceipt::PlaceMove(lawful) = every_kind().remove(1) else {
            panic!("the second row is a move");
        };
        let nobody = PlaceMoveReceipt {
            persons: 0,
            ..lawful.clone()
        };
        let within = PlaceMoveReceipt {
            from_pool: lawful.host_pool,
            from_member: lawful.host_member,
            ..lawful
        };
        for row in [nobody, within] {
            assert_eq!(
                encode(&[AdjustmentReceipt::PlaceMove(row)], 5, &mut Vec::new()),
                Err(MaterialWorldError::Wire)
            );
        }
    }

    #[test]
    fn a_move_ends_people_where_they_went() {
        let rows = every_kind();
        let host = member(4, 5, 10, 0);
        let from = member(6, 7, 2, 3);
        assert_eq!(validate(&rows, &[host.clone(), from.clone()]), Ok(()));
        let moves = PlaceMoves::new(&rows).expect("the moves sum");
        assert_eq!(moves.closing(&host), Ok((13, 0)));
        assert_eq!(moves.closing(&from), Ok((2, 0)));
    }

    #[test]
    fn a_move_of_more_than_were_looking_or_of_an_unknown_member_is_refused() {
        let rows = every_kind();
        let host = member(4, 5, 10, 0);
        assert_eq!(
            validate(&rows, &[host.clone(), member(6, 7, 3, 2)]),
            Err(MaterialWorldError::Wire)
        );
        assert_eq!(validate(&rows, &[host]), Err(MaterialWorldError::Wire));
    }

    #[test]
    fn a_held_price_is_explained_by_its_rest_and_its_raise() {
        let rests = Rests::new(&every_kind()).expect("the rests read");
        let product = (
            SiteId::from_bytes([1; 32]),
            GoodId::from_bytes([2; 32]),
            UnitId::from_bytes([3; 32]),
        );
        let micro = Currency::from_micro_units;
        assert!(rests.explains(product, micro(4_000_000), micro(5_500_000)));
        assert!(!rests.explains(product, micro(4_000_000), micro(4_000_000)));
        assert!(!rests.explains(product, micro(4_000_000), micro(5_500_001)));
        let other = (product.0, product.1, UnitId::from_bytes([4; 32]));
        assert!(!rests.explains(other, micro(4_000_000), micro(4_000_000)));
        let only_rest = Rests::new(&every_kind()[3..4]).expect("the rest reads");
        assert!(only_rest.explains(product, micro(4_000_000), micro(4_000_000)));
        assert!(!only_rest.explains(product, micro(4_000_000), micro(5_500_000)));
        assert!(!Rests::default().explains(product, micro(4_000_000), micro(4_000_000)));
    }

    #[test]
    fn a_raise_without_its_rest_or_a_repeated_rest_is_refused() {
        let rows = every_kind();
        assert_eq!(Rests::new(&rows[4..5]), Err(MaterialWorldError::Wire));
        assert_eq!(
            Rests::new(&[rows[3].clone(), rows[3].clone()]),
            Err(MaterialWorldError::Wire)
        );
    }

    #[test]
    fn two_stop_rows_of_one_workplace_are_refused() {
        let mut rows = every_kind();
        rows.push(rows[2].clone());
        assert_eq!(
            validate(&rows, &[member(4, 5, 10, 0), member(6, 7, 2, 3)]),
            Err(MaterialWorldError::Wire)
        );
    }
}

#[cfg(test)]
mod money_use_tests {
    use super::*;

    /// A business that adds a machine because another earns 14% a year where its owners ask 10%.
    const LAWFUL: MoneyUseReceipt = MoneyUseReceipt {
        period: 5,
        process_id: ProcessId::from_bytes([12; 32]),
        site_id: SiteId::from_bytes([1; 32]),
        chosen: MoneyUse::Grow,
        machine_yearly_bps: 1_400,
        step_yearly_bps: None,
        least_yearly_bps: 1_000,
        size_before: 200,
        size_after: 202,
    };

    #[test]
    fn a_use_its_own_figures_do_not_allow_is_refused() {
        let encoded =
            |row: MoneyUseReceipt| encode(&[AdjustmentReceipt::MoneyUse(row)], 5, &mut Vec::new());
        assert_eq!(encoded(LAWFUL), Ok(()));
        for row in [
            // It grows though a machine earns less than its owners ask, or shrinks as it grows.
            MoneyUseReceipt {
                machine_yearly_bps: 999,
                ..LAWFUL
            },
            MoneyUseReceipt {
                size_after: 199,
                ..LAWFUL
            },
            // It keeps its size and changes it.
            MoneyUseReceipt {
                chosen: MoneyUse::Keep,
                ..LAWFUL
            },
            // It takes a step it did not weigh.
            MoneyUseReceipt {
                chosen: MoneyUse::SaveLabor,
                ..LAWFUL
            },
            // It lets machines go though another pays, or lets idle ones go and keeps them.
            MoneyUseReceipt {
                chosen: MoneyUse::LetGo,
                size_after: 198,
                ..LAWFUL
            },
            MoneyUseReceipt {
                chosen: MoneyUse::LetIdleGo,
                size_after: 200,
                ..LAWFUL
            },
            MoneyUseReceipt {
                period: 6,
                ..LAWFUL
            },
        ] {
            assert_eq!(encoded(row), Err(MaterialWorldError::Wire), "{row:?}");
        }
    }
}

#[cfg(test)]
mod advance_return_tests {
    use super::*;

    fn lawful() -> AdvanceReturnReceipt {
        AdvanceReturnReceipt {
            period: 5,
            order_id: OrderId::from_bytes([10; 32]),
            maker_site_id: SiteId::from_bytes([1; 32]),
            buyer_site_id: SiteId::from_bytes([2; 32]),
            units: 3,
            advance_per_unit: Currency::from_micro_units(50),
        }
    }

    #[test]
    fn an_advance_returned_on_no_unit_for_nothing_or_to_its_own_maker_is_refused() {
        let encoded = |row: AdvanceReturnReceipt| {
            encode(&[AdjustmentReceipt::AdvanceReturn(row)], 5, &mut Vec::new())
        };
        assert_eq!(encoded(lawful()), Ok(()));
        let changed: [fn(&mut AdvanceReturnReceipt); 4] = [
            |r| r.units = 0,
            |r| r.advance_per_unit = Currency::from_micro_units(0),
            |r| r.buyer_site_id = r.maker_site_id,
            |r| r.period = 6,
        ];
        for change in changed {
            let mut row = lawful();
            change(&mut row);
            assert_eq!(encoded(row), Err(MaterialWorldError::Wire));
        }
    }
}

#[cfg(test)]
mod delivery_payment_tests {
    use super::*;

    fn lawful() -> DeliveryPaymentReceipt {
        DeliveryPaymentReceipt {
            period: 5,
            order_id: OrderId::from_bytes([10; 32]),
            maker_site_id: SiteId::from_bytes([1; 32]),
            buyer_site_id: SiteId::from_bytes([2; 32]),
            funded_units: 4,
            sent_units: 3,
            unit_price: Currency::from_micro_units(900),
            advance_per_unit: Currency::from_micro_units(100),
        }
    }

    #[test]
    fn a_delivery_payment_round_trips_in_the_row_of_every_kind() {
        let row = AdjustmentReceipt::DeliveryPayment(lawful());
        let mut bytes = Vec::new();
        encode(std::slice::from_ref(&row), 5, &mut bytes).expect("a lawful row");
        assert_eq!(bytes.len(), ADJUSTMENT_BYTES);
        assert_eq!(bytes[0], 10);
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(decode(&mut cursor, 5), Ok(row));
        assert_eq!(cursor.position, bytes.len());
    }

    #[test]
    fn a_delivery_payment_of_nothing_or_of_more_sent_than_funded_is_refused() {
        let encoded = |row: DeliveryPaymentReceipt| {
            encode(
                &[AdjustmentReceipt::DeliveryPayment(row)],
                5,
                &mut Vec::new(),
            )
        };
        assert_eq!(encoded(lawful()), Ok(()));
        let without_advance = DeliveryPaymentReceipt {
            advance_per_unit: Currency::from_micro_units(0),
            sent_units: 0,
            ..lawful()
        };
        assert_eq!(encoded(without_advance), Ok(()));
        let changed: [fn(&mut DeliveryPaymentReceipt); 6] = [
            |r| r.funded_units = 0,
            |r| r.sent_units = 5,
            |r| r.unit_price = Currency::from_micro_units(0),
            |r| r.advance_per_unit = Currency::from_micro_units(-1),
            |r| r.buyer_site_id = r.maker_site_id,
            |r| r.period = 6,
        ];
        for change in changed {
            let mut row = lawful();
            change(&mut row);
            assert_eq!(encoded(row), Err(MaterialWorldError::Wire));
        }
    }
}

#[cfg(test)]
mod restock_sizing_tests {
    use super::*;

    fn lawful() -> RestockSizingReceipt {
        RestockSizingReceipt {
            period: 5,
            order_id: OrderId::from_bytes([10; 32]),
            target_stock: 40,
            maximum_purchase: 12,
            moved_ask: 3,
        }
    }

    #[test]
    fn a_restock_sizing_round_trips_in_the_row_of_every_kind() {
        let row = AdjustmentReceipt::RestockSizing(lawful());
        let mut bytes = Vec::new();
        encode(std::slice::from_ref(&row), 5, &mut bytes).expect("a lawful row");
        assert_eq!(bytes.len(), ADJUSTMENT_BYTES);
        assert_eq!(bytes[0], 11);
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(decode(&mut cursor, 5), Ok(row));
        assert_eq!(cursor.position, bytes.len());
        // The kind after it is no kind.
        bytes[0] = 12;
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(decode(&mut cursor, 5), Err(MaterialWorldError::Wire));
    }

    #[test]
    fn a_restock_sizing_of_another_period_or_with_a_pad_byte_is_refused() {
        let mut other = lawful();
        other.period = 6;
        let mut bytes = Vec::new();
        assert_eq!(
            encode(&[AdjustmentReceipt::RestockSizing(other)], 5, &mut bytes),
            Err(MaterialWorldError::Wire)
        );
        let mut bytes = Vec::new();
        encode(&[AdjustmentReceipt::RestockSizing(lawful())], 5, &mut bytes).expect("lawful");
        *bytes.last_mut().expect("a row") = 1;
        let mut cursor = ReceiptCursor {
            bytes: &bytes,
            position: 0,
        };
        assert_eq!(decode(&mut cursor, 5), Err(MaterialWorldError::Wire));
    }
}
