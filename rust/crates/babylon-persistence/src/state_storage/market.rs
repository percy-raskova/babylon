//! The share market of a state whose version it adds 300 to (D261225-every-company-has-a-share-price): its index and its
//! lines. It is the state's last tail, after the public debt books where the version names those too, and is kept
//! whole, as section 90.
use super::schema::Cursor;
use super::StorageError;
use babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS;

/// The section the market is stored as.
pub(super) const SECTION: u16 = 90;

/// The index, in millionths of a point.
const INDEX: usize = 8;
/// After its kind, a line's id; then its books, its yearly sales, costs and other gains, its price and its
/// remembered price, `i128` each.
const LINE: usize = 32 + 6 * 16;

/// Walks every line, which the circuit bounds by its general bound.
pub(super) fn walk(c: &mut Cursor<'_>) -> Result<(), StorageError> {
    c.take(INDEX)?;
    let lines = c.number(4)?;
    if lines > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(StorageError::Count);
    }
    for _ in 0..lines {
        c.tag(&[1, 2])?;
        c.take(LINE)?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::{walk, Cursor, StorageError, INDEX, LINE};
    use babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS;

    /// A market as the state writes it, with a line of each kind given.
    pub(in super::super) fn market(kinds: &[u8]) -> Vec<u8> {
        let mut out = 10_000_000_000_u64.to_be_bytes().to_vec();
        out.extend_from_slice(&u32::try_from(kinds.len()).expect("few lines").to_be_bytes());
        for (at, kind) in (11_u8..).zip(kinds) {
            out.push(*kind);
            out.extend_from_slice(&[at; LINE]);
        }
        out
    }

    fn walked(bytes: &[u8]) -> Result<(), StorageError> {
        let mut cursor = Cursor::new(bytes);
        walk(&mut cursor)?;
        cursor.done()
    }

    #[test]
    fn a_market_is_walked_to_its_last_byte() {
        let bytes = market(&[1, 1, 2]);
        assert_eq!(bytes.len(), INDEX + 4 + 3 * (1 + LINE));
        assert!(walked(&bytes).is_ok());
        assert!(walked(&market(&[])).is_ok());
        assert!(walked(&bytes[..bytes.len() - 1]).is_err());
        assert!(matches!(
            walked(&[bytes.as_slice(), &[0]].concat()),
            Err(StorageError::Trailing)
        ));
    }

    #[test]
    fn a_line_of_an_unknown_kind_and_more_lines_than_the_circuit_holds_are_refused() {
        for kind in [0, 3] {
            assert!(matches!(
                walked(&market(&[kind])),
                Err(StorageError::Framing)
            ));
        }
        let mut bytes = market(&[]);
        let past = u32::try_from(MAX_MATERIAL_CIRCUIT_ROWS + 1).expect("the bound fits");
        bytes[INDEX..].copy_from_slice(&past.to_be_bytes());
        assert!(matches!(walked(&bytes), Err(StorageError::Count)));
    }
}
