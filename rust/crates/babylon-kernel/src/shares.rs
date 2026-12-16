//! Exact shares of a whole by counts (ADR348 R2): cumulative floors, so the parts and the rest
//! always sum to the whole and the same input always gives the same parts.

/// A whole split over counted parts: what each part gets, in the parts' order, and what is left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shares {
    /// Each part's share, in the order the parts were given.
    pub parts: Vec<u128>,
    /// What the parts leave of the whole.
    pub rest: u128,
}

/// Split `total` over `parts`, each a count out of `base`, by cumulative floors.
///
/// Part i gets `floor(total * K_i / N) - floor(total * K_(i-1) / N)`, where `K_i` is the sum of
/// parts 1 to i and `N` is `base`, or `K_n` where the parts count more than `base`. The rest
/// keeps `total - floor(total * K_n / N)`. So the parts and the rest sum to `total` exactly; the
/// remainder a floor leaves falls to the parts after it and last to the rest; and the same input
/// always gives the same parts. With no count at all (`base` and every part zero) the rest keeps
/// `total`.
///
/// Returns `None` when a sum of counts or a product leaves `u128`.
#[must_use]
pub fn cumulative_floor_shares(total: u128, parts: &[u64], base: u64) -> Option<Shares> {
    let mut counted: u128 = 0;
    for part in parts {
        counted = counted.checked_add(u128::from(*part))?;
    }
    let whole = counted.max(u128::from(base));
    if whole == 0 {
        return Some(Shares {
            parts: vec![0; parts.len()],
            rest: total,
        });
    }
    let mut shares = Vec::with_capacity(parts.len());
    let mut running: u128 = 0;
    let mut given: u128 = 0;
    for part in parts {
        running = running.checked_add(u128::from(*part))?;
        let reached = total.checked_mul(running)? / whole;
        shares.push(reached.checked_sub(given)?);
        given = reached;
    }
    Some(Shares {
        parts: shares,
        rest: total.checked_sub(given)?,
    })
}

#[cfg(test)]
mod tests {
    use super::{cumulative_floor_shares, Shares};

    fn sum(shares: &Shares) -> u128 {
        shares.parts.iter().sum::<u128>() + shares.rest
    }

    #[test]
    fn the_parts_and_the_rest_sum_to_the_whole() {
        let shares = cumulative_floor_shares(800_800, &[4, 3, 1], 5_005).expect("fits");
        assert_eq!(shares.parts, vec![640, 480, 160]);
        assert_eq!(shares.rest, 800_800 - 1_280);
        assert_eq!(sum(&shares), 800_800);
    }

    #[test]
    fn the_remainder_of_each_floor_falls_after_it_and_last_to_the_rest() {
        // 10 * 1 / 3 = 3.33: the first part gets 3; 10 * 2 / 3 = 6.67: the second gets 6 - 3 = 3;
        // the rest keeps the 4 the floors left.
        let shares = cumulative_floor_shares(10, &[1, 1], 3).expect("fits");
        assert_eq!(shares.parts, vec![3, 3]);
        assert_eq!(shares.rest, 4);
        let pair = cumulative_floor_shares(10, &[2], 3).expect("fits");
        assert_eq!(pair.parts, vec![6]);
        assert_eq!(pair.rest, 4);
    }

    #[test]
    fn the_same_input_gives_the_same_parts() {
        let first = cumulative_floor_shares(1_234_567_891, &[7, 0, 13, 2], 997).expect("fits");
        let second = cumulative_floor_shares(1_234_567_891, &[7, 0, 13, 2], 997).expect("fits");
        assert_eq!(first, second);
        assert_eq!(first.parts[1], 0);
        assert_eq!(sum(&first), 1_234_567_891);
    }

    #[test]
    fn parts_that_count_more_than_the_base_take_the_whole() {
        let shares = cumulative_floor_shares(999, &[3, 2], 4).expect("fits");
        assert_eq!(shares.rest, 0);
        assert_eq!(sum(&shares), 999);
        assert_eq!(shares.parts, vec![599, 400]);
    }

    #[test]
    fn with_no_count_the_rest_keeps_the_whole() {
        let shares = cumulative_floor_shares(55, &[], 0).expect("fits");
        assert_eq!(
            shares,
            Shares {
                parts: vec![],
                rest: 55
            }
        );
        let zero = cumulative_floor_shares(55, &[0, 0], 0).expect("fits");
        assert_eq!(zero.parts, vec![0, 0]);
        assert_eq!(zero.rest, 55);
    }

    #[test]
    fn a_product_past_u128_is_refused() {
        assert_eq!(cumulative_floor_shares(u128::MAX, &[2], 3), None);
    }
}
