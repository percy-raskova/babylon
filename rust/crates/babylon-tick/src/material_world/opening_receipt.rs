//! The opening's records in receipt format 23: the market's receipt, the households' want and tier rows and
//! the public program receipts. Each family is fixed width and in strict key order; a reader refuses a row its
//! own rule or its key does not explain.
use super::{MaterialWorldError, ReceiptCursor};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, HouseholdTierReceipt, HouseholdWantReceipt,
    MarketClearingReceipt, MarketMoment, OrderId, PublicAccountId, PublicProgramKey,
    PublicProgramReceipt, SiteId, UnitId, WantTier,
};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialWorldError>;

/// One market row: period, moment, site, good, unit, two prices, three quantities, two counts.
pub const MARKET_BYTES: usize = 8 + 1 + 3 * 32 + 2 * 16 + 3 * 8 + 2 * 4;
/// One want row: period, account, tier, seller, good, unit, order, two quantities, two prices.
pub const WANT_BYTES: usize = 8 + 32 + 1 + 4 * 32 + 2 * 8 + 2 * 16;
/// One tier row: period, account, tier, two values.
pub const TIER_BYTES: usize = 8 + 32 + 1 + 2 * 16;
/// One program row: period, public account, key length, key padded to 32, recipient, rank, persons, three
/// amounts.
pub const PROGRAM_BYTES: usize = 8 + 32 + 1 + 32 + 32 + 4 + 8 + 3 * 16;

/// The longest program key, and the width its bytes are padded to.
const KEY_BYTES: usize = 32;

fn money(cursor: &mut ReceiptCursor<'_>) -> Result<Currency> {
    Ok(Currency::from_micro_units(i128::from_be_bytes(
        cursor.take()?,
    )))
}

fn put_money(out: &mut Vec<u8>, amount: Currency) {
    out.extend_from_slice(&amount.micro_units().to_be_bytes());
}

fn count(cursor: &mut ReceiptCursor<'_>) -> Result<u32> {
    Ok(u32::from_be_bytes(cursor.take()?))
}

fn moment(tag: u8) -> Result<MarketMoment> {
    match tag {
        1 => Ok(MarketMoment::HouseholdGoods),
        2 => Ok(MarketMoment::Utility),
        3 => Ok(MarketMoment::LocalService),
        4 => Ok(MarketMoment::Restocking),
        _ => Err(MaterialWorldError::Wire),
    }
}

fn tier(tag: u8) -> Result<WantTier> {
    match tag {
        2 => Ok(WantTier::Comfort),
        3 => Ok(WantTier::Luxury),
        _ => Err(MaterialWorldError::Wire),
    }
}

fn market_rule(row: &MarketClearingReceipt, tick: u64) -> Result<()> {
    row.validate().map_err(|_| MaterialWorldError::Wire)?;
    if row.period == tick {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

fn want_rule(row: &HouseholdWantReceipt, tick: u64) -> Result<()> {
    row.validate().map_err(|_| MaterialWorldError::Wire)?;
    if row.period == tick {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

fn tier_rule(row: &HouseholdTierReceipt, tick: u64) -> Result<()> {
    row.validate().map_err(|_| MaterialWorldError::Wire)?;
    if row.period == tick {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

fn program_rule(row: &PublicProgramReceipt, tick: u64) -> Result<()> {
    row.validate().map_err(|_| MaterialWorldError::Wire)?;
    if row.period == tick {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

/// Write the market rows.
///
/// # Errors
/// `Wire` for a row its own rule refuses or of another period.
pub(super) fn encode_markets(
    rows: &[MarketClearingReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for row in rows {
        market_rule(row, tick)?;
        out.extend_from_slice(&row.period.to_be_bytes());
        out.push(row.moment as u8);
        out.extend_from_slice(&row.site_id.as_bytes());
        out.extend_from_slice(&row.good_id.as_bytes());
        out.extend_from_slice(&row.unit_id.as_bytes());
        put_money(out, row.quote_price);
        put_money(out, row.clearing_price);
        for quantity in [row.supply, row.demand_at_quote, row.sold_quantity] {
            out.extend_from_slice(&quantity.to_be_bytes());
        }
        out.extend_from_slice(&row.bidders.to_be_bytes());
        out.extend_from_slice(&row.served_bidders.to_be_bytes());
    }
    Ok(())
}

/// Read one market row.
///
/// # Errors
/// `Wire` for truncation, an unknown moment, a row its own rule refuses or of another period.
pub(super) fn decode_market(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<MarketClearingReceipt> {
    let period = cursor.u64()?;
    let [tag] = cursor.take()?;
    let row = MarketClearingReceipt {
        period,
        moment: moment(tag)?,
        site_id: SiteId::from_bytes(cursor.take()?),
        good_id: GoodId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        quote_price: money(cursor)?,
        clearing_price: money(cursor)?,
        supply: cursor.u64()?,
        demand_at_quote: cursor.u64()?,
        sold_quantity: cursor.u64()?,
        bidders: count(cursor)?,
        served_bidders: count(cursor)?,
    };
    market_rule(&row, tick)?;
    Ok(row)
}

/// Write the want rows.
///
/// # Errors
/// `Wire` for a row its own rule refuses or of another period.
pub(super) fn encode_wants(
    rows: &[HouseholdWantReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for row in rows {
        want_rule(row, tick)?;
        out.extend_from_slice(&row.period.to_be_bytes());
        out.extend_from_slice(&row.principal_id.as_bytes());
        out.push(row.tier as u8);
        out.extend_from_slice(&row.seller_site_id.as_bytes());
        out.extend_from_slice(&row.good_id.as_bytes());
        out.extend_from_slice(&row.unit_id.as_bytes());
        out.extend_from_slice(&row.order_id.as_bytes());
        out.extend_from_slice(&row.wanted_quantity.to_be_bytes());
        out.extend_from_slice(&row.bought_quantity.to_be_bytes());
        put_money(out, row.posted_price);
        put_money(out, row.unit_price);
    }
    Ok(())
}

/// Read one want row.
///
/// # Errors
/// `Wire` for truncation, an unknown tier, a row its own rule refuses or of another period.
pub(super) fn decode_want(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<HouseholdWantReceipt> {
    let period = cursor.u64()?;
    let principal_id = FinalDemandPrincipalId::from_bytes(cursor.take()?);
    let [tag] = cursor.take()?;
    let row = HouseholdWantReceipt {
        period,
        principal_id,
        tier: tier(tag)?,
        seller_site_id: SiteId::from_bytes(cursor.take()?),
        good_id: GoodId::from_bytes(cursor.take()?),
        unit_id: UnitId::from_bytes(cursor.take()?),
        order_id: OrderId::from_bytes(cursor.take()?),
        wanted_quantity: cursor.u64()?,
        bought_quantity: cursor.u64()?,
        posted_price: money(cursor)?,
        unit_price: money(cursor)?,
    };
    want_rule(&row, tick)?;
    Ok(row)
}

/// Write the tier rows.
///
/// # Errors
/// `Wire` for a row its own rule refuses or of another period.
pub(super) fn encode_tiers(
    rows: &[HouseholdTierReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for row in rows {
        tier_rule(row, tick)?;
        out.extend_from_slice(&row.period.to_be_bytes());
        out.extend_from_slice(&row.principal_id.as_bytes());
        out.push(row.tier as u8);
        put_money(out, row.wanted_value);
        put_money(out, row.bought_value);
    }
    Ok(())
}

/// Read one tier row.
///
/// # Errors
/// `Wire` for truncation, an unknown tier, a row its own rule refuses or of another period.
pub(super) fn decode_tier(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<HouseholdTierReceipt> {
    let period = cursor.u64()?;
    let principal_id = FinalDemandPrincipalId::from_bytes(cursor.take()?);
    let [tag] = cursor.take()?;
    let row = HouseholdTierReceipt {
        period,
        principal_id,
        tier: tier(tag)?,
        wanted_value: money(cursor)?,
        bought_value: money(cursor)?,
    };
    tier_rule(&row, tick)?;
    Ok(row)
}

/// Write the program rows; a key is its length and its bytes padded with zeros to 32.
///
/// # Errors
/// `Wire` for a row its own rule refuses, of another period, or with a key outside 1 to 32 bytes.
pub(super) fn encode_programs(
    rows: &[PublicProgramReceipt],
    tick: u64,
    out: &mut Vec<u8>,
) -> Result<()> {
    for row in rows {
        program_rule(row, tick)?;
        let key = row.program.as_str().as_bytes();
        let length = u8::try_from(key.len()).map_err(|_| MaterialWorldError::Wire)?;
        if key.is_empty() || key.len() > KEY_BYTES {
            return Err(MaterialWorldError::Wire);
        }
        let mut padded = [0_u8; KEY_BYTES];
        padded[..key.len()].copy_from_slice(key);
        out.extend_from_slice(&row.period.to_be_bytes());
        out.extend_from_slice(&row.public_account.as_bytes());
        out.push(length);
        out.extend_from_slice(&padded);
        out.extend_from_slice(&row.recipient.as_bytes());
        out.extend_from_slice(&row.rank.to_be_bytes());
        out.extend_from_slice(&row.covered_persons.to_be_bytes());
        for amount in [row.due, row.paid, row.unfunded] {
            put_money(out, amount);
        }
    }
    Ok(())
}

/// Read one program row.
///
/// # Errors
/// `Wire` for truncation, a key length outside 1 to 32, a pad byte that is not zero, a key the engine
/// refuses, a row its own rule refuses or of another period.
pub(super) fn decode_program(
    cursor: &mut ReceiptCursor<'_>,
    tick: u64,
) -> Result<PublicProgramReceipt> {
    let period = cursor.u64()?;
    let public_account = PublicAccountId::from_bytes(cursor.take()?);
    let [length] = cursor.take()?;
    let padded: [u8; KEY_BYTES] = cursor.take()?;
    let length = usize::from(length);
    if length == 0 || length > KEY_BYTES || padded[length..].iter().any(|&byte| byte != 0) {
        return Err(MaterialWorldError::Wire);
    }
    let text = std::str::from_utf8(&padded[..length]).map_err(|_| MaterialWorldError::Wire)?;
    let row = PublicProgramReceipt {
        period,
        public_account,
        program: PublicProgramKey::new(text).map_err(|_| MaterialWorldError::Wire)?,
        recipient: FinalDemandPrincipalId::from_bytes(cursor.take()?),
        rank: count(cursor)?,
        covered_persons: cursor.u64()?,
        due: money(cursor)?,
        paid: money(cursor)?,
        unfunded: money(cursor)?,
    };
    program_rule(&row, tick)?;
    Ok(row)
}

fn ordered<T, K: Ord>(rows: &[T], key: impl Fn(&T) -> K) -> Result<()> {
    if rows.windows(2).all(|pair| key(&pair[0]) < key(&pair[1])) {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

/// The families' keys, each strictly increasing, and every want row's tier among the tier rows: a want row
/// of an account and tier that has no tier row is refused. The check is one pass over each family and one
/// search a want row.
///
/// # Errors
/// `Wire` for a family out of its key order, a repeated key, or a want row without its tier row.
pub(super) fn validate(
    markets: &[MarketClearingReceipt],
    wants: &[HouseholdWantReceipt],
    tiers: &[HouseholdTierReceipt],
    programs: &[PublicProgramReceipt],
) -> Result<()> {
    ordered(markets, |row| {
        (row.moment as u8, row.site_id, row.good_id, row.unit_id)
    })?;
    ordered(wants, |row| {
        (
            row.principal_id,
            row.tier as u8,
            row.good_id,
            row.unit_id,
            row.seller_site_id,
        )
    })?;
    ordered(tiers, |row| (row.principal_id, row.tier as u8))?;
    ordered(programs, |row| {
        (row.public_account, row.program.clone(), row.recipient)
    })?;
    for want in wants {
        tiers
            .binary_search_by_key(&(want.principal_id, want.tier as u8), |row| {
                (row.principal_id, row.tier as u8)
            })
            .map_err(|_| MaterialWorldError::Wire)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn market() -> MarketClearingReceipt {
        MarketClearingReceipt {
            period: 3,
            moment: MarketMoment::HouseholdGoods,
            site_id: SiteId::from_bytes([1; 32]),
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            quote_price: Currency::from_micro_units(4_000_000),
            clearing_price: Currency::from_micro_units(7_058_824),
            supply: 240,
            demand_at_quote: 300,
            sold_quantity: 240,
            bidders: 3,
            served_bidders: 3,
        }
    }

    fn want() -> HouseholdWantReceipt {
        HouseholdWantReceipt {
            period: 3,
            principal_id: FinalDemandPrincipalId::from_bytes([4; 32]),
            tier: WantTier::Comfort,
            seller_site_id: SiteId::from_bytes([1; 32]),
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            order_id: OrderId::from_bytes([5; 32]),
            wanted_quantity: 50,
            bought_quantity: 20,
            posted_price: Currency::from_micro_units(4_000_000),
            unit_price: Currency::from_micro_units(7_058_824),
        }
    }

    fn tier_row() -> HouseholdTierReceipt {
        HouseholdTierReceipt {
            period: 3,
            principal_id: FinalDemandPrincipalId::from_bytes([4; 32]),
            tier: WantTier::Comfort,
            wanted_value: Currency::from_micro_units(200_000_000),
            bought_value: Currency::from_micro_units(80_000_000),
        }
    }

    fn program() -> PublicProgramReceipt {
        PublicProgramReceipt {
            period: 3,
            public_account: PublicAccountId::from_bytes([6; 32]),
            program: PublicProgramKey::new("no_earner").expect("a key"),
            recipient: FinalDemandPrincipalId::from_bytes([4; 32]),
            rank: 2,
            covered_persons: 7,
            due: Currency::from_micro_units(480_000_000),
            paid: Currency::from_micro_units(400_000_000),
            unfunded: Currency::from_micro_units(80_000_000),
        }
    }

    fn cursor(bytes: &[u8]) -> ReceiptCursor<'_> {
        ReceiptCursor { bytes, position: 0 }
    }

    #[test]
    fn a_market_row_round_trips_in_its_width() {
        let mut bytes = Vec::new();
        encode_markets(&[market()], 3, &mut bytes).expect("the row encodes");
        assert_eq!(bytes.len(), MARKET_BYTES);
        assert_eq!(MARKET_BYTES, 169);
        assert_eq!(bytes[8], 1);
        assert_eq!(decode_market(&mut cursor(&bytes), 3), Ok(market()));
    }

    #[test]
    fn a_want_row_round_trips_in_its_width() {
        let mut bytes = Vec::new();
        encode_wants(&[want()], 3, &mut bytes).expect("the row encodes");
        assert_eq!(bytes.len(), WANT_BYTES);
        assert_eq!(WANT_BYTES, 217);
        assert_eq!(decode_want(&mut cursor(&bytes), 3), Ok(want()));
    }

    #[test]
    fn a_tier_row_round_trips_in_its_width() {
        let mut bytes = Vec::new();
        encode_tiers(&[tier_row()], 3, &mut bytes).expect("the row encodes");
        assert_eq!(bytes.len(), TIER_BYTES);
        assert_eq!(TIER_BYTES, 73);
        assert_eq!(decode_tier(&mut cursor(&bytes), 3), Ok(tier_row()));
    }

    #[test]
    fn a_program_row_round_trips_in_its_width() {
        let mut bytes = Vec::new();
        encode_programs(&[program()], 3, &mut bytes).expect("the row encodes");
        assert_eq!(bytes.len(), PROGRAM_BYTES);
        assert_eq!(PROGRAM_BYTES, 165);
        assert_eq!(bytes[40], 9);
        assert!(bytes[50..73].iter().all(|&byte| byte == 0));
        assert_eq!(decode_program(&mut cursor(&bytes), 3), Ok(program()));
    }

    #[test]
    fn a_program_key_with_a_dirty_pad_or_a_bad_length_is_refused() {
        let mut bytes = Vec::new();
        encode_programs(&[program()], 3, &mut bytes).expect("the row encodes");
        let mut dirty = bytes.clone();
        dirty[60] = 1;
        assert_eq!(
            decode_program(&mut cursor(&dirty), 3),
            Err(MaterialWorldError::Wire)
        );
        for length in [0, 33] {
            let mut wrong = bytes.clone();
            wrong[40] = length;
            assert_eq!(
                decode_program(&mut cursor(&wrong), 3),
                Err(MaterialWorldError::Wire)
            );
        }
    }

    #[test]
    fn a_row_of_another_period_or_against_its_own_rule_is_refused() {
        let mut bytes = Vec::new();
        assert_eq!(
            encode_markets(&[market()], 4, &mut bytes),
            Err(MaterialWorldError::Wire)
        );
        let mut oversold = want();
        oversold.bought_quantity = 51;
        assert_eq!(
            encode_wants(&[oversold], 3, &mut bytes),
            Err(MaterialWorldError::Wire)
        );
        let mut unbalanced = program();
        unbalanced.unfunded = Currency::from_micro_units(1);
        assert_eq!(
            encode_programs(&[unbalanced], 3, &mut bytes),
            Err(MaterialWorldError::Wire)
        );
        let mut market_bytes = Vec::new();
        encode_markets(&[market()], 3, &mut market_bytes).expect("the row encodes");
        market_bytes[8] = 5;
        assert_eq!(
            decode_market(&mut cursor(&market_bytes), 3),
            Err(MaterialWorldError::Wire)
        );
    }

    #[test]
    fn rows_out_of_key_order_are_refused() {
        let mut later = market();
        later.site_id = SiteId::from_bytes([9; 32]);
        assert_eq!(validate(&[market(), later.clone()], &[], &[], &[]), Ok(()));
        assert_eq!(
            validate(&[later, market()], &[], &[], &[]),
            Err(MaterialWorldError::Wire)
        );
        assert_eq!(
            validate(&[], &[want(), want()], &[tier_row()], &[]),
            Err(MaterialWorldError::Wire)
        );
        assert_eq!(
            validate(&[], &[], &[], &[program(), program()]),
            Err(MaterialWorldError::Wire)
        );
    }

    #[test]
    fn a_want_row_without_its_tier_row_is_refused() {
        assert_eq!(validate(&[], &[want()], &[tier_row()], &[]), Ok(()));
        assert_eq!(
            validate(&[], &[want()], &[], &[]),
            Err(MaterialWorldError::Wire)
        );
    }
}
