use super::{OppositionError, Pole, Reading, Share, Sides};

/// A small sequence of whole numbers that repeats for its seed, so a failing case can be found again.
struct Numbers(u64);

impl Numbers {
    /// The next number under `limit`.
    fn under(&mut self, limit: u64) -> u64 {
        // Steele, Lea and Flood's SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % limit
    }

    /// From none to eleven members, a third of whose amounts are zero.
    fn members(&mut self) -> Vec<Sides> {
        let amount = |numbers: &mut Self| {
            if numbers.under(3) == 0 {
                0
            } else {
                u128::from(numbers.under(1_000))
            }
        };
        (0..self.under(12))
            .map(|_| Sides {
                a: amount(self),
                b: amount(self),
            })
            .collect()
    }
}

const CASES: usize = 4_000;

fn sides(a: u128, b: u128) -> Sides {
    Sides { a, b }
}

fn read(members: &[Sides]) -> Option<Reading> {
    Reading::of(members.iter().copied()).expect("small amounts")
}

/// Whether `a` is at most `b`, by cross-multiplying amounts small enough to.
fn at_most(a: Share, b: Share) -> bool {
    a.part() * b.whole() <= b.part() * a.whole()
}

fn equal(a: Share, b: Share) -> bool {
    at_most(a, b) && at_most(b, a)
}

#[test]
fn nobody_who_gives_nothing_makes_a_reading() {
    assert_eq!(read(&[]), None);
    assert_eq!(read(&[sides(0, 0), sides(0, 0)]), None);
}

#[test]
fn members_who_lean_opposite_ways_balance_and_keep_their_gap() {
    let reading = read(&[sides(9, 1), sides(1, 9)]).expect("two members");
    assert_eq!(reading.leading(), None);
    assert_eq!(reading.balance().part(), 0);
    assert_eq!((reading.gap().part(), reading.gap().whole()), (16, 20));
}

#[test]
fn one_member_s_gap_is_its_balance() {
    let reading = read(&[sides(3, 8)]).expect("a member");
    assert_eq!(reading.leading(), Some(Pole::B));
    assert_eq!(reading.balance(), reading.gap());
    assert_eq!((reading.gap().part(), reading.gap().whole()), (5, 11));
}

#[test]
fn the_laws_of_a_reading_hold_on_every_case() {
    let mut numbers = Numbers(361);
    for _ in 0..CASES {
        let members = numbers.members();
        let Some(reading) = read(&members) else {
            assert!(members.iter().all(|m| *m == Sides::default()));
            continue;
        };
        let (balance, gap) = (reading.balance(), reading.gap());
        let total = reading.sides();
        assert_eq!(balance.part() == 0, total.a == total.b);
        assert_eq!(reading.leading().is_none(), total.a == total.b);
        assert_eq!(gap.part() == 0, members.iter().all(|m| m.a == m.b));
        assert!(gap.part() <= gap.whole());
        assert!(at_most(balance, gap));
        let opposed = members.iter().any(|m| m.a > m.b) && members.iter().any(|m| m.b > m.a);
        assert_eq!(equal(balance, gap), !opposed, "{members:?}");
        assert_eq!(
            gap.part() == gap.whole(),
            members.iter().all(|m| m.a == 0 || m.b == 0),
            "{members:?}"
        );

        let swapped: Vec<_> = members.iter().map(|m| sides(m.b, m.a)).collect();
        let swapped = read(&swapped).expect("the same amounts");
        assert_eq!((swapped.balance(), swapped.gap()), (balance, gap));
        assert_eq!(
            swapped.leading(),
            reading.leading().map(|pole| match pole {
                Pole::A => Pole::B,
                Pole::B => Pole::A,
            })
        );

        let times = u128::from(1 + numbers.under(50));
        let scaled: Vec<_> = members
            .iter()
            .map(|m| sides(m.a * times, m.b * times))
            .collect();
        let scaled = read(&scaled).expect("the same amounts");
        assert_eq!(scaled.leading(), reading.leading());
        assert!(equal(scaled.balance(), balance) && equal(scaled.gap(), gap));
    }
}

/// ADR420 K6, zoom: gathering members into parts, and parts into a whole, keeps the balance and never widens
/// the gap; the gap stays the same exactly when no part holds members that lean opposite ways.
#[test]
fn a_whole_read_from_its_parts_keeps_the_balance_and_never_widens_the_gap() {
    let mut numbers = Numbers(420);
    for _ in 0..CASES {
        let members = numbers.members();
        let mut parts: Vec<Vec<Sides>> = vec![Vec::new(); 4];
        for member in &members {
            let part = usize::try_from(numbers.under(4)).expect("under four");
            parts[part].push(*member);
        }
        let whole = read(&members);
        let gathered: Vec<_> = parts
            .iter()
            .filter_map(|part| read(part))
            .map(Reading::sides)
            .collect();
        let zoomed = read(&gathered);
        assert_eq!(whole.map(Reading::sides), zoomed.map(Reading::sides));
        let (Some(whole), Some(zoomed)) = (whole, zoomed) else {
            continue;
        };
        assert_eq!(whole.balance(), zoomed.balance());
        assert!(at_most(zoomed.gap(), whole.gap()));
        let divided = parts
            .iter()
            .any(|part| part.iter().any(|m| m.a > m.b) && part.iter().any(|m| m.b > m.a));
        assert_eq!(equal(zoomed.gap(), whole.gap()), !divided, "{parts:?}");
    }
}

#[test]
fn an_engaged_amount_past_128_bits_is_refused_and_the_widest_is_read() {
    let widest = Reading::of([sides(u128::MAX, 0)])
        .expect("128 bits hold it")
        .expect("a reading");
    assert_eq!(widest.gap().whole(), u128::MAX);
    for members in [
        vec![sides(u128::MAX, 1)],
        vec![sides(u128::MAX, 0), sides(1, 0)],
        vec![sides(u128::MAX / 2 + 1, 0), sides(0, u128::MAX / 2 + 1)],
    ] {
        assert_eq!(Reading::of(members), Err(OppositionError::Overflow));
    }
}
