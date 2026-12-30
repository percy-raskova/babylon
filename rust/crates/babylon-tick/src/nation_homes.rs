//! Who owns, who rents and who is put out, by nation (ADR436).
//!
//! A household group's homes are one book (ADR430, ADR431), and no home in it carries a nation. This deals the book's
//! own counts over the group's nations, so that the nations' counts come to the group's. Who owns at the opening is
//! the Census's count by nation. After that nothing of its own moves them: a home is lost by the rule of the book,
//! which is that households with nobody at work miss the payment, so those put out are dealt by who of each nation is
//! out of work, and that is the hiring of ADR482.

use crate::class_orientation::HomeStanding;

/// Homes and households of a group's people of one nation, in whole households.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NationHomes {
    pub owns: u64,
    pub rents: u64,
    /// Those with no home of their own as the period closed.
    pub without: u64,
    /// Those whom the court's officers put out in the period, tenants and owners.
    pub put_out: u64,
}

impl NationHomes {
    /// The counts in the order of the fields.
    #[must_use]
    pub const fn counts(self) -> [u64; 4] {
        [self.owns, self.rents, self.without, self.put_out]
    }

    /// Its households.
    #[must_use]
    pub const fn households(self) -> u64 {
        self.owns + self.rents + self.without
    }
}

/// What one nation brings to a group's deal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NationShare {
    /// The group's persons that the nation alone stands for.
    pub persons: u64,
    /// Those of them at work, and those who look for it.
    pub at_work: u64,
    pub looking: u64,
}

/// `total` dealt over rows of a weight and a most, by weight in whole units: what a full row cannot take goes to the
/// others. What no row with a weight can take goes to those with room. The parts come to `total`, or to all the room
/// where that is less.
#[must_use]
pub fn deal(total: u64, rows: &[(u128, u64)]) -> Vec<u64> {
    let mut given = vec![0_u64; rows.len()];
    let room = rows
        .iter()
        .fold(0_u64, |all, row| all.saturating_add(row.1));
    let mut left = total.min(room);
    while left > 0 {
        let open: Vec<u64> = rows
            .iter()
            .zip(&given)
            .map(|(row, given)| row.1 - given)
            .collect();
        let weighed = rows
            .iter()
            .zip(&open)
            .any(|(row, open)| *open > 0 && row.0 > 0);
        let weights: Vec<u128> = rows
            .iter()
            .zip(&open)
            .map(|(row, open)| match open {
                0 => 0,
                _ if weighed => row.0,
                room => u128::from(*room),
            })
            .collect();
        let all: u128 = weights.iter().sum();
        let share = |weight: &u128| u128::from(left).saturating_mul(*weight);
        let whole = |weight: &u128| u64::try_from(share(weight) / all).unwrap_or(u64::MAX);
        let full = weights
            .iter()
            .zip(&open)
            .any(|(weight, open)| whole(weight) > *open);
        let mut parts: Vec<u64> = weights
            .iter()
            .zip(&open)
            .map(|(weight, open)| whole(weight).min(*open))
            .collect();
        let rest = left - parts.iter().sum::<u64>();
        if !full {
            // The rest is less than one each: the largest fractions take one, the first of equals first.
            let mut order: Vec<usize> = (0..rows.len())
                .filter(|at| weights[*at] > 0 && parts[*at] < open[*at])
                .collect();
            order.sort_by_key(|at| std::cmp::Reverse(share(&weights[*at]) % all));
            for at in order
                .into_iter()
                .take(usize::try_from(rest).unwrap_or(usize::MAX))
            {
                parts[at] += 1;
            }
        }
        for (given, part) in given.iter_mut().zip(&parts) {
            *given += part;
        }
        left -= parts.iter().sum::<u64>();
    }
    given
}

/// Each nation's households of the group, by its persons.
fn households(home: &HomeStanding, shares: &[NationShare]) -> Vec<u64> {
    let rows: Vec<_> = shares
        .iter()
        .map(|share| (u128::from(share.persons), home.households))
        .collect();
    deal(home.households, &rows)
}

/// The group's homes over its nations as the game opens: owning by `owns_bps`, how many of a nation's households own
/// in the whole county, and being without a home by who does not own.
#[must_use]
pub fn open(home: &HomeStanding, shares: &[NationShare], owns_bps: &[u64]) -> Vec<NationHomes> {
    let mut nations: Vec<NationHomes> = households(home, shares)
        .into_iter()
        .map(|rents| NationHomes {
            rents,
            ..NationHomes::default()
        })
        .collect();
    let rows: Vec<_> = nations
        .iter()
        .zip(owns_bps)
        .map(|(nation, owns)| (u128::from(nation.rents) * u128::from(*owns), nation.rents))
        .collect();
    for (nation, owns) in nations.iter_mut().zip(deal(home.owned, &rows)) {
        nation.owns = owns;
        nation.rents -= owns;
    }
    let rows: Vec<_> = nations
        .iter()
        .map(|nation| (u128::from(nation.rents), nation.rents))
        .collect();
    for (nation, without) in nations.iter_mut().zip(deal(home.without, &rows)) {
        nation.without = without;
        nation.rents -= without;
    }
    nations
}

/// Those put out of the `lived_in` homes of each nation, dealt by who of it is out of work.
fn put_out(total: u64, lived_in: &[u64], shares: &[NationShare]) -> Vec<u64> {
    const MILLION: u128 = 1_000_000;
    let rows: Vec<_> = lived_in
        .iter()
        .zip(shares)
        .map(|(homes, share)| {
            let idle = match share.at_work + share.looking {
                // Nobody of them works or looks, so none of them is paid.
                0 => MILLION,
                force => u128::from(share.looking) * MILLION / u128::from(force),
            };
            (u128::from(*homes) * idle, *homes)
        })
        .collect();
    deal(total, &rows)
}

/// Move the nations' homes of one group through a closed period, to the counts the group's own book closed with.
///
/// Those put out leave the homes they lived in. Whoever has no home as the period closes is dealt over those who had
/// none or lost one, and whoever owns over those who still do, because landlords and sellers do not ask for a nation
/// yet (left open by ADR436). Everyone else rents.
pub fn close(home: &HomeStanding, shares: &[NationShare], nations: &mut [NationHomes]) {
    let tenants: Vec<u64> = nations.iter().map(|nation| nation.rents).collect();
    let owners: Vec<u64> = nations.iter().map(|nation| nation.owns).collect();
    let tenants = put_out(home.tenants_put_out, &tenants, shares);
    let owners = put_out(home.owners_put_out, &owners, shares);
    let households = households(home, shares);
    for (nation, (tenants, owners)) in nations.iter_mut().zip(tenants.iter().zip(&owners)) {
        nation.owns -= owners;
        nation.put_out = tenants + owners;
        nation.without += nation.put_out;
    }
    let rows: Vec<_> = nations
        .iter()
        .zip(&households)
        .map(|(nation, all)| (u128::from(nation.owns), *all))
        .collect();
    let owns = deal(home.owned, &rows);
    let rows: Vec<_> = nations
        .iter()
        .zip(households.iter().zip(&owns))
        .map(|(nation, (all, owns))| (u128::from(nation.without), all - owns))
        .collect();
    let without = deal(home.without, &rows);
    for (at, nation) in nations.iter_mut().enumerate() {
        nation.owns = owns[at];
        nation.without = without[at];
        nation.rents = households[at] - owns[at] - without[at];
    }
}

#[cfg(test)]
#[path = "nation_homes_tests.rs"]
mod tests;
