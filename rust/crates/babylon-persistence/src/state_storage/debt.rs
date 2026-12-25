//! The public debt books of a state of version 35 to 46 (ADR362): one book for each public account that keeps
//! one, with its terms, its ledger and its claims. They are the state's last tail, after the rows of the
//! processes' techniques where the version names those too, and are kept whole, as section 79.
use super::schema::Cursor;
use super::StorageError;
use babylon_material_circuit::{DEBT_YEAR_PERIODS, MAX_MATERIAL_CIRCUIT_ROWS};

/// The section the books are stored as.
pub(super) const SECTION: u16 = 79;

/// A book's account, its rate as u32 and its skips as u16. The tag of the claim it pays first follows.
const TERMS: usize = 32 + 4 + 2;
/// After that tag come the receipts of the last year, counted as u32: one for each period, `i128` each.
const RECEIVED: usize = 16;
/// After them: what the force asked and was paid, and the last opening's sale, service due, service paid and
/// repayment, `i128` each; then the last opening's lenders as u32.
const LEDGER: usize = 6 * 16 + 4;
/// The memory where its flag is set: three counts as u64, the skips as u32 and the arrears as `i128`.
const MEMORY: usize = 3 * 8 + 4 + 16;
/// One claim: the holder, then the principal, the arrears and the interest due, `i128` each.
const CLAIM: usize = 32 + 3 * 16;

/// Walks every book. A state of these versions holds at least one book: the circuit writes a state without
/// books under a version without them. The circuit bounds the books and each book's claims by its general bound.
pub(super) fn walk(c: &mut Cursor<'_>) -> Result<(), StorageError> {
    let books = c.number(4)?;
    if books == 0 || books > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(StorageError::Count);
    }
    for _ in 0..books {
        c.take(TERMS)?;
        c.tag(&[1, 2])?;
        let year = c.number(4)?;
        if year > DEBT_YEAR_PERIODS as usize {
            return Err(StorageError::Count);
        }
        c.take(year * RECEIVED)?;
        c.take(LEDGER)?;
        if c.tag(&[0, 1])? == 1 {
            c.take(MEMORY)?;
        }
        let claims = c.number(4)?;
        if claims > MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(StorageError::Count);
        }
        c.take(claims.checked_mul(CLAIM).ok_or(StorageError::Bounds)?)?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::{walk, Cursor, StorageError, CLAIM, LEDGER, MEMORY, RECEIVED, TERMS};
    use babylon_material_circuit::{DEBT_YEAR_PERIODS, MAX_MATERIAL_CIRCUIT_ROWS};

    /// One book as the state writes it: the account of `account` bytes, the claim it pays first, a memory of
    /// `memory` bytes where it has one, and one claim for each holder byte.
    fn book(account: u8, protects: u8, memory: Option<u8>, holders: &[u8]) -> Vec<u8> {
        let mut out = vec![account; 32];
        out.extend_from_slice(&359_u32.to_be_bytes());
        out.extend_from_slice(&0b101_u16.to_be_bytes());
        out.push(protects);
        out.extend_from_slice(&2_u32.to_be_bytes());
        out.extend(std::iter::repeat_n(3, 2 * RECEIVED + LEDGER));
        out.push(u8::from(memory.is_some()));
        if let Some(byte) = memory {
            out.extend(std::iter::repeat_n(byte, MEMORY));
        }
        out.extend_from_slice(
            &u32::try_from(holders.len())
                .expect("few claims")
                .to_be_bytes(),
        );
        for holder in holders {
            out.extend_from_slice(&[*holder; 32]);
            out.extend(std::iter::repeat_n(7, 3 * 16));
        }
        out
    }

    /// The books of a state: one that protects its creditors, remembers nothing and owes two holders, and one
    /// that protects the force, has a memory and owes nobody.
    pub(in super::super) fn books() -> Vec<u8> {
        let mut out = 2_u32.to_be_bytes().to_vec();
        out.extend(book(21, 1, None, &[31, 32]));
        out.extend(book(22, 2, Some(5), &[]));
        out
    }

    fn walked(bytes: &[u8]) -> Result<(), StorageError> {
        let mut cursor = Cursor::new(bytes);
        walk(&mut cursor)?;
        cursor.done()
    }

    #[test]
    fn the_books_are_walked_to_their_last_byte() {
        let bytes = books();
        assert_eq!(
            bytes.len(),
            4 + 2 * (TERMS + 1 + 4 + 2 * RECEIVED + LEDGER + 1 + 4) + MEMORY + 2 * CLAIM
        );
        assert!(walked(&bytes).is_ok());
        assert!(walked(&bytes[..bytes.len() - 1]).is_err());
        assert!(matches!(
            walked(&[bytes.as_slice(), &[0]].concat()),
            Err(StorageError::Trailing)
        ));
    }

    #[test]
    fn a_book_s_order_and_memory_flag_are_of_a_known_kind() {
        let one = |protects, memory| {
            let mut bytes = 1_u32.to_be_bytes().to_vec();
            bytes.extend(book(21, protects, memory, &[31]));
            bytes
        };
        assert!(walked(&one(1, Some(5))).is_ok());
        assert!(walked(&one(2, None)).is_ok());
        for protects in [0, 3] {
            assert!(matches!(
                walked(&one(protects, None)),
                Err(StorageError::Framing)
            ));
        }
        let mut flagged = one(1, None);
        flagged[4 + TERMS + 1 + 4 + 2 * RECEIVED + LEDGER] = 2;
        assert!(matches!(walked(&flagged), Err(StorageError::Framing)));
    }

    #[test]
    fn no_book_and_counts_past_the_circuit_s_bound_are_refused() {
        let past = u32::try_from(MAX_MATERIAL_CIRCUIT_ROWS + 1).expect("the bound fits");
        // A state with debt books holds one at least.
        assert!(matches!(
            walked(&0_u32.to_be_bytes()),
            Err(StorageError::Count)
        ));
        assert!(matches!(
            walked(&past.to_be_bytes()),
            Err(StorageError::Count)
        ));
        // One book whose receipts are counted past a year.
        let mut bytes = 1_u32.to_be_bytes().to_vec();
        bytes.extend(book(21, 1, None, &[31]));
        let year = 4 + TERMS + 1;
        bytes[year..year + 4].copy_from_slice(&(DEBT_YEAR_PERIODS + 1).to_be_bytes());
        assert!(matches!(walked(&bytes), Err(StorageError::Count)));
        // One book whose claims are counted past the bound.
        let mut bytes = 1_u32.to_be_bytes().to_vec();
        bytes.extend(book(21, 1, None, &[]));
        let count = bytes.len() - 4;
        bytes[count..].copy_from_slice(&past.to_be_bytes());
        assert!(matches!(walked(&bytes), Err(StorageError::Count)));
        // Claims counted within the bound and not all there.
        bytes[count..].copy_from_slice(&2_u32.to_be_bytes());
        bytes.extend(std::iter::repeat_n(7, CLAIM));
        assert!(matches!(walked(&bytes), Err(StorageError::Framing)));
    }
}
