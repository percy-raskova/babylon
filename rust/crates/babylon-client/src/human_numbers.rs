//! Grouped quantities and rounded money for the native client.

/// Group an unsigned quantity without narrowing its range.
pub(crate) fn grouped(value: u128) -> String {
    let raw = value.to_string();
    let mut text = String::with_capacity(raw.len() + raw.len() / 3);
    for (index, byte) in raw.bytes().enumerate() {
        if index > 0 && (raw.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(char::from(byte));
    }
    text
}

const MICROS_PER_UNIT: u128 = 1_000_000;

/// Display common-currency micros for reading, rounded half away from zero, grouped and signed: a small amount to
/// the cent, one of a thousand or more in whole units, and past a million in millions, billions or trillions to one
/// decimal.
/// Under ten cents it keeps two figures that say something, so a price of a fraction of a cent is not nothing. The
/// amount itself stays exact where it is kept. A negative sum that rounds to nothing carries no sign.
pub(crate) fn money(micros: i128) -> String {
    /// From here a sum would round to a thousand, which is told in whole units.
    const TO_THE_CENT_UNDER: u128 = 999_995_000;
    let amount = micros.unsigned_abs();
    if amount >= TO_THE_CENT_UNDER {
        return currency_at_a_glance(micros);
    }
    let sign = if micros < 0 { "-" } else { "" };
    // The step the amount is rounded to: a cent, or less where a cent would hide it.
    let step = match amount {
        1..100 => 1,
        100..1_000 => 10,
        1_000..10_000 => 100,
        10_000..100_000 => 1_000,
        _ => 10_000,
    };
    let rounded = (amount + step / 2) / step * step;
    let fraction = format!("{:06}", rounded % MICROS_PER_UNIT);
    let digits = fraction.trim_end_matches('0').len().max(2);
    format!(
        "{sign}${}.{}",
        grouped(rounded / MICROS_PER_UNIT),
        &fraction[..digits]
    )
}

/// Display common-currency micros rounded to the whole unit (half away from zero), grouped and
/// signed as `money` writes them, with no cents. A negative sum that rounds to nothing
/// carries no sign.
pub(crate) fn currency_to_dollar(micros: i128) -> String {
    let amount = micros.unsigned_abs();
    let whole = amount / MICROS_PER_UNIT;
    // A u128 divided by 10^6, plus one, cannot overflow.
    let units = if amount % MICROS_PER_UNIT >= MICROS_PER_UNIT / 2 {
        whole + 1
    } else {
        whole
    };
    let sign = if micros < 0 && units > 0 { "-" } else { "" };
    format!("{sign}${}", grouped(units))
}

/// Display common-currency micros for a glance: whole units under a million, and past it millions, billions or
/// trillions to one decimal place, rounded half away from zero.
pub(crate) fn currency_at_a_glance(micros: i128) -> String {
    let sign = if micros < 0 { "-" } else { "" };
    past_a_million(micros.unsigned_abs())
        .map_or_else(|| currency_to_dollar(micros), |sum| format!("{sign}${sum}"))
}

/// A sum of payments, which is never below zero, as [`currency_at_a_glance`] tells one.
pub(crate) fn payments_at_a_glance(micros: u128) -> String {
    currency_at_a_glance(i128::try_from(micros).unwrap_or(i128::MAX))
}

/// So many people, in words: "1 person", "2,410 people".
pub(crate) fn people(count: u64) -> String {
    let noun = if count == 1 { "person" } else { "people" };
    format!("{} {noun}", grouped(count.into()))
}

/// Display micro-hours for a glance, rounded as [`currency_at_a_glance`] rounds a sum.
pub(crate) fn hours_at_a_glance(micro_hours: u128) -> String {
    let hours = past_a_million(micro_hours).unwrap_or_else(|| micro_hours_to_hour(micro_hours));
    format!("{hours} hours")
}

/// An amount in micros of its unit, in millions, billions or trillions to one decimal place. None under a million.
fn past_a_million(amount: u128) -> Option<String> {
    const MILLION: u128 = 1_000_000 * 1_000_000;
    // A sum that would round up to a thousand of one word is already told in the next.
    let (scale, word) = if amount >= 999_950 * MILLION {
        (1_000_000 * MILLION, "trillion")
    } else if amount >= 999_950_000_000_000 {
        (1_000 * MILLION, "billion")
    } else if amount >= MILLION {
        (MILLION, "million")
    } else {
        return None;
    };
    let tenth = scale / 10;
    // A u128 divided by 10^11 at least, plus one, cannot overflow.
    let tenths = amount / tenth + u128::from(amount % tenth >= tenth / 2);
    let (whole, part) = (grouped(tenths / 10), tenths % 10);
    Some(if part == 0 {
        format!("{whole} {word}")
    } else {
        format!("{whole}.{part} {word}")
    })
}

/// Micro-hours as an exact decimal of hours, trailing zeros dropped, the whole hours grouped:
/// `239_921_875` is "239.921875".
pub(crate) fn micro_hours(value: u128) -> String {
    let whole = grouped(value / 1_000_000);
    let fraction = format!("{:06}", value % 1_000_000);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        whole
    } else {
        format!("{whole}.{fraction}")
    }
}

/// Micro-hours to the nearest whole hour, half up, grouped as `grouped` groups.
pub(crate) fn micro_hours_to_hour(value: u128) -> String {
    let whole = value / 1_000_000;
    // A u128 divided by 10^6, plus one, cannot overflow.
    let half_or_more = value % 1_000_000 >= 500_000;
    grouped(if half_or_more { whole + 1 } else { whole })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_for_reading_keeps_cents_for_small_amounts_alone() {
        assert_eq!(money(25_363_636), "$25.36");
        assert_eq!(money(480_000_000), "$480.00");
        assert_eq!(money(999_994_999), "$999.99");
        assert_eq!(money(999_995_000), "$1,000");
        assert_eq!(money(1_823_645_000), "$1,824");
        assert_eq!(money(10_000_000_000), "$10,000");
        assert_eq!(money(757_073_499_999), "$757,073");
        assert_eq!(money(91_102_923_453_438), "$91.1 million");
        assert_eq!(money(-2_500_000_000_000_000), "-$2.5 billion");
        assert_eq!(money(0), "$0.00");
        assert_eq!(
            hours_at_a_glance(592_300_000_000_000_000),
            "592.3 billion hours"
        );
        assert_eq!(hours_at_a_glance(1_234_000_000), "1,234 hours");
        assert_eq!(money(-5_000), "-$0.005");
        let widest = "$170,141,183,460,469,231,731.7 trillion";
        assert_eq!(money(i128::MAX), widest);
        assert_eq!(money(i128::MIN), format!("-{widest}"));
    }

    #[test]
    fn a_price_under_a_cent_is_not_told_as_nothing() {
        assert_eq!(money(12_345), "$0.012");
        assert_eq!(money(99_999), "$0.10");
        assert_eq!(money(3_456), "$0.0035");
        assert_eq!(money(7), "$0.000007");
        assert_eq!(money(123_456), "$0.12");
    }

    #[test]
    fn money_to_the_dollar_rounds_half_away_from_zero_and_shows_no_cents() {
        assert_eq!(currency_to_dollar(1_285_714_290_000), "$1,285,714");
        assert_eq!(currency_to_dollar(1_499_999), "$1");
        assert_eq!(currency_to_dollar(1_500_000), "$2");
        assert_eq!(currency_to_dollar(0), "$0");
        assert_eq!(currency_to_dollar(-2_500_000), "-$3");
        assert_eq!(currency_to_dollar(-499_999), "$0");
        assert!(currency_to_dollar(i128::MIN).starts_with("-$"));
    }

    #[test]
    fn money_at_a_glance_is_told_in_millions_and_billions() {
        assert_eq!(currency_at_a_glance(9_125_000_000), "$9,125");
        assert_eq!(currency_at_a_glance(999_999_499_999), "$999,999");
        assert_eq!(currency_at_a_glance(32_450_000_000_000), "$32.5 million");
        assert_eq!(currency_at_a_glance(63_000_000_000_000), "$63 million");
        assert_eq!(currency_at_a_glance(999_949_999_999_999), "$999.9 million");
        assert_eq!(currency_at_a_glance(999_950_000_000_000), "$1 billion");
        assert_eq!(currency_at_a_glance(-1_250_000_000_000), "-$1.3 million");
        assert_eq!(
            currency_at_a_glance(999_949_999_999_999_999),
            "$999.9 billion"
        );
        assert_eq!(
            currency_at_a_glance(2_569_400_000_000_000_000),
            "$2.6 trillion"
        );
        assert_eq!(payments_at_a_glance(999_950_000_000_000_000), "$1 trillion");
        assert!(payments_at_a_glance(u128::MAX).ends_with(" trillion"));
    }

    #[test]
    fn one_person_is_not_people() {
        assert_eq!(people(1), "1 person");
        assert_eq!(people(0), "0 people");
        assert_eq!(people(2_410), "2,410 people");
    }

    #[test]
    fn micro_hours_are_written_exactly() {
        assert_eq!(micro_hours(239_921_875), "239.921875");
        assert_eq!(micro_hours(1_000_000), "1");
        assert_eq!(micro_hours(2_222_222), "2.222222");
        assert_eq!(micro_hours(0), "0");
        assert_eq!(micro_hours(1_234_000_000), "1,234");
        assert_eq!(micro_hours_to_hour(237_500_000), "238");
        assert_eq!(micro_hours_to_hour(237_499_999), "237");
        assert!(micro_hours_to_hour(u128::MAX).starts_with("340,282,366"));
    }
}
