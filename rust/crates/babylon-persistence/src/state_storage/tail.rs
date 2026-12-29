//! The public programs' tail of a state of version 25 or 26: each budget's rule, the programs and the
//! layoff records. It follows the financial contributions and is kept whole, as section 75.
use super::schema::Cursor;
use super::StorageError;
use babylon_material_circuit::{
    MAX_LAYOFF_PERIODS, MAX_MATERIAL_CIRCUIT_ROWS, MAX_PUBLIC_PROGRAMS, MAX_STAFFING_MEMBERS,
};

/// The section the tail is stored as.
pub(super) const SECTION: u16 = 75;

/// Walks the whole tail. `budgets` is the count of the state's public budgets, which the rules repeat.
pub(super) fn walk(c: &mut Cursor<'_>, budgets: usize) -> Result<(), StorageError> {
    rules(c, budgets)?;
    programs(c)?;
    layoffs(c)
}

/// One rule byte for each public budget, in the budgets' order.
fn rules(c: &mut Cursor<'_>, budgets: usize) -> Result<(), StorageError> {
    if c.number(4)? != budgets {
        return Err(StorageError::Framing);
    }
    for _ in 0..budgets {
        c.tag(&[1, 2])?;
    }
    Ok(())
}

/// Per program: its key, payer, rank, terms and recipients; under terms of tag 3 each recipient's own
/// amount follows the recipients. Terms of tag 4, food aid, are two bytes, and those of tags 5, a preference,
/// and 6, a set-aside, are none; none of the three names a recipient.
fn programs(c: &mut Cursor<'_>) -> Result<(), StorageError> {
    let count = c.number(4)?;
    if count > MAX_PUBLIC_PROGRAMS {
        return Err(StorageError::Count);
    }
    let mut all = 0_usize;
    for _ in 0..count {
        let key = c.number(1)?;
        if key == 0 || key > 32 {
            return Err(StorageError::Framing);
        }
        c.take(key + 32 + 4)?;
        let terms = c.tag(&[1, 2, 3, 4, 5, 6])?;
        c.take(match terms {
            1 => 16,
            4 => 2,
            5 | 6 => 0,
            _ => 4,
        })?;
        let recipients = c.number(4)?;
        all = all.checked_add(recipients).ok_or(StorageError::Bounds)?;
        if (recipients == 0) != matches!(terms, 4..=6) || all > MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(StorageError::Count);
        }
        let width = if terms == 3 { 32 + 16 } else { 32 };
        c.take(recipients * width)?;
    }
    Ok(())
}

/// Per record: the member, the hours of the job lost, and a counted list of cohorts.
fn layoffs(c: &mut Cursor<'_>) -> Result<(), StorageError> {
    let count = c.number(4)?;
    if count > MAX_STAFFING_MEMBERS {
        return Err(StorageError::Count);
    }
    for _ in 0..count {
        c.take(32 + 8)?;
        let cohorts = c.number(1)?;
        if cohorts > MAX_LAYOFF_PERIODS {
            return Err(StorageError::Count);
        }
        c.take(cohorts * 8)?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::{walk, Cursor, StorageError};

    /// A tail for `budgets` budgets: one program of each kind of terms, food aid, a preference and a set-aside
    /// with no recipient, and one layoff record.
    pub(in super::super) fn tail(budgets: u32) -> Vec<u8> {
        let mut out = budgets.to_be_bytes().to_vec();
        out.extend((0..budgets).map(|at| if at % 2 == 0 { 2 } else { 1 }));
        out.extend_from_slice(&6_u32.to_be_bytes());
        for (key, terms, body, own) in [
            ("no_earner", 1_u8, 16_usize, 0_usize),
            ("laid_off", 2, 4, 0),
            ("own_share", 3, 4, 16),
            ("by_rule", 4, 2, 0),
            ("taking", 5, 0, 0),
            ("contracts", 6, 0, 0),
        ] {
            out.push(u8::try_from(key.len()).expect("a short key"));
            out.extend_from_slice(key.as_bytes());
            out.extend_from_slice(&[7; 32]);
            out.extend_from_slice(&1_u32.to_be_bytes());
            out.push(terms);
            out.extend(std::iter::repeat_n(3, body));
            let recipients = if terms >= 4 { 0_u8 } else { 2 };
            out.extend_from_slice(&u32::from(recipients).to_be_bytes());
            out.extend(std::iter::repeat_n(9, 32 * usize::from(recipients)));
            out.extend(std::iter::repeat_n(5, 2 * own));
        }
        out.extend_from_slice(&1_u32.to_be_bytes());
        out.extend_from_slice(&[11; 40]);
        out.push(2);
        out.extend_from_slice(&[13; 16]);
        out
    }

    fn walked(bytes: &[u8], budgets: usize) -> Result<(), StorageError> {
        let mut cursor = Cursor::new(bytes);
        walk(&mut cursor, budgets)?;
        cursor.done()
    }

    #[test]
    fn a_tail_is_walked_to_its_last_byte() {
        let bytes = tail(2);
        assert!(walked(&bytes, 2).is_ok());
        assert!(walked(&bytes[..bytes.len() - 1], 2).is_err());
        assert!(matches!(
            walked(&[bytes.as_slice(), &[0]].concat(), 2),
            Err(StorageError::Trailing)
        ));
    }

    #[test]
    fn the_rules_are_one_for_each_budget_and_of_a_known_kind() {
        let bytes = tail(2);
        assert!(matches!(walked(&bytes, 3), Err(StorageError::Framing)));
        let mut unknown = bytes;
        unknown[4] = 3;
        assert!(matches!(walked(&unknown, 2), Err(StorageError::Framing)));
    }

    #[test]
    fn counts_past_the_engine_s_bounds_are_refused() {
        let empty = [0_u32.to_be_bytes(), 0_u32.to_be_bytes()].concat();
        let with = |programs: u32, layoffs: u32| {
            let mut bytes = 0_u32.to_be_bytes().to_vec();
            bytes.extend_from_slice(&programs.to_be_bytes());
            if programs == 0 {
                bytes.extend_from_slice(&layoffs.to_be_bytes());
            }
            bytes
        };
        assert!(walked(&[0_u32.to_be_bytes().as_slice(), &empty].concat(), 0).is_ok());
        assert!(matches!(walked(&with(257, 0), 0), Err(StorageError::Count)));
        assert!(matches!(
            walked(&with(0, 131_073), 0),
            Err(StorageError::Count)
        ));
        // Food aid names no recipient, and every other program names one.
        for (terms, body, recipients) in [(4_u8, 2_usize, 1_u32), (2, 4, 0)] {
            let mut bytes = 0_u32.to_be_bytes().to_vec();
            bytes.extend_from_slice(&1_u32.to_be_bytes());
            bytes.extend_from_slice(&[1, b'p']);
            bytes.extend_from_slice(&[7; 32 + 4]);
            bytes.push(terms);
            bytes.extend(std::iter::repeat_n(3, body));
            bytes.extend_from_slice(&recipients.to_be_bytes());
            bytes.extend_from_slice(&[9; 32]);
            assert!(matches!(walked(&bytes, 0), Err(StorageError::Count)));
        }
        // A layoff record of 14 cohorts, one more than the longest window.
        let mut long = with(0, 1);
        long.extend_from_slice(&[11; 40]);
        long.push(14);
        long.extend_from_slice(&[0; 14 * 8]);
        assert!(matches!(walked(&long, 0), Err(StorageError::Count)));
    }
}
