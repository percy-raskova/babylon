//! The `[homes]` table (ADR430): who rents in the county, what for, and the landlords who own the rented homes.

use super::NationalGamePolicyError as Error;
use babylon_kernel::currency::Currency;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    HomeLoanTerms, HomesAfterTerms, HomesTerms, LATE_STEPS, REDEEM_STEPS, SPREAD_AT,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A county's homes as the game opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameHomesPolicy {
    pub county: CountyGeoid,
    /// Of each household group's households, those who rent, in basis points, by the group's budget label.
    pub renters_bps: BTreeMap<String, u64>,
    /// What the landlord gets for a home a period, beyond the upkeep its tenant already buys.
    pub rent: Currency,
    /// What a landlord must get for a home: no rent falls below it.
    pub floor_rent: Currency,
    /// Homes empty as the game opens, of all homes to let, in basis points.
    pub empty_bps: u64,
    /// The share of its rents a mortgaged landlord owes its lender, in basis points.
    pub mortgage_bps: u64,
    /// Periods of what it pays its lender that a landlord keeps in hand; of its rents, at a mortgage's share,
    /// where it owes none.
    pub reserve_periods: u64,
    /// The figures of the court and of the fights.
    pub terms: HomesTerms,
    /// The landlords with a name of their own, then the pools of the rest.
    pub landlords: Vec<GameLandlord>,
    pub pools: Vec<GameLandlordPool>,
    /// The homes people own.
    pub owned: GameOwnedHomes,
    /// The people without a home.
    pub without: GameWithoutHomes,
}

/// The people without a home of their own as the game opens (ADR432), and whom landlords refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWithoutHomes {
    /// Of each landlord's homes, those closed to anyone with a record of a removal, in basis points.
    pub closed_bps: u64,
    /// The figures of a record and of the wait. The shelters hold the households that open in them.
    pub terms: HomesAfterTerms,
    /// The hours a household without a home loses in a period.
    pub hours_lost: u64,
    /// People staying with others, in shelters and outside.
    pub staying: u64,
    pub sheltered: u64,
    pub outside: u64,
    /// Of them, those who lost their home to something the game doesn't cause, in basis points: they find one and
    /// nobody takes their place.
    pub other_causes_bps: u64,
    /// Of them, the share in each household group, in basis points, by the group's budget label.
    pub groups_bps: BTreeMap<String, u64>,
}

/// The homes people own as the game opens (ADR431): what one costs, and the loans on them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameOwnedHomes {
    /// What the lenders are called together.
    pub lender_label: String,
    pub price: Currency,
    /// What a home with a loan pays its lender a period.
    pub payment: Currency,
    /// The periods a loan ran for when it was made.
    pub term_periods: u64,
    pub terms: HomeLoanTerms,
    /// The loans of each household group, by the group's budget label. A group not named owes nothing.
    pub loans: BTreeMap<String, GameHomeLoans>,
}

/// The loans of one household group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameHomeLoans {
    /// Of the homes the group owns, those with a loan, in basis points.
    pub share_bps: u64,
    /// The periods left on the first of its loans to end and on the last; as many end in each period between.
    pub soonest: u64,
    pub latest: u64,
}

/// One landlord with a name of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLandlord {
    pub key: String,
    /// The name the player reads.
    pub label: String,
    pub company: bool,
    pub mortgaged: bool,
    pub homes: u64,
    pub rent: Currency,
}

/// The rest of the county's landlords of one kind, kept as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameLandlordPool {
    pub key: String,
    /// The name the player reads.
    pub label: String,
    pub company: bool,
    pub mortgaged: bool,
    /// Its share of the rented homes no named landlord lets, in basis points.
    pub share_bps: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawHomes {
    evidence_class: String,
    county: String,
    renters_bps: BTreeMap<String, u64>,
    renters_source: String,
    /// Whole dollars.
    rent_usd: u64,
    rent_source: String,
    floor_rent_usd: u64,
    empty_bps: u64,
    mortgage_bps: u64,
    mortgage_source: String,
    reserve_periods: u64,
    removals_a_period: u64,
    removals_source: String,
    rent_share_bps: u64,
    catch_up_bps: u64,
    strike_cut_bps: u64,
    court_periods: u64,
    lender_periods: u64,
    meeting_homes: u64,
    officer_hours: u64,
    neighbor_hours: u64,
    landlord: Vec<RawLandlord>,
    pool: Vec<RawPool>,
    owned: RawOwned,
    without: RawWithout,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWithout {
    closed_bps: u64,
    record_periods: u64,
    record_source: String,
    moves_bps: u64,
    moves_source: String,
    shelter_bps: u64,
    shelter_source: String,
    host_hours: u64,
    hours_lost: u64,
    spread_bps: [u64; SPREAD_AT.len()],
    spread_source: String,
    staying: u64,
    sheltered: u64,
    outside: u64,
    other_causes_bps: u64,
    other_causes_source: String,
    groups_bps: BTreeMap<String, u64>,
    count_source: String,
}

impl RawWithout {
    /// The table admitted: every share a part of a whole, and the spread never falling as rents rise.
    fn admit(self) -> Option<GameWithoutHomes> {
        let sources = [
            &self.record_source,
            &self.moves_source,
            &self.shelter_source,
            &self.spread_source,
            &self.other_causes_source,
            &self.count_source,
        ];
        let shares = [
            self.closed_bps,
            self.moves_bps,
            self.shelter_bps,
            self.other_causes_bps,
        ];
        let sound = sources.into_iter().all(|text| !text.trim().is_empty())
            && shares.into_iter().all(|share| share <= 10_000)
            && self.record_periods > 0
            && self.host_hours > 0
            && self.spread_bps.is_sorted()
            && self.spread_bps.iter().all(|share| *share <= 10_000)
            && self.groups_bps.values().sum::<u64>() == 10_000;
        sound.then_some(GameWithoutHomes {
            closed_bps: self.closed_bps,
            terms: HomesAfterTerms {
                record_periods: self.record_periods,
                moves_bps: self.moves_bps,
                beds: 0,
                shelter_bps: self.shelter_bps,
                host_hours: self.host_hours,
                spread_bps: self.spread_bps,
            },
            hours_lost: self.hours_lost,
            staying: self.staying,
            sheltered: self.sheltered,
            outside: self.outside,
            other_causes_bps: self.other_causes_bps,
            groups_bps: self.groups_bps,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOwned {
    lender_label: String,
    price_usd: u64,
    price_source: String,
    payment_usd: u64,
    payment_source: String,
    loans: BTreeMap<String, GameHomeLoans>,
    loans_source: String,
    interest_billionths: u64,
    term_periods: u64,
    late_periods: u64,
    redeem_periods: u64,
    long_redeem_periods: u64,
    mostly_owed_bps: u64,
    law_source: String,
}

impl RawOwned {
    /// The table admitted: every figure in the range the homes step takes.
    fn admit(self) -> Option<GameOwnedHomes> {
        let steps = |periods: u64, most: usize| {
            usize::try_from(periods).is_ok_and(|periods| (1..=most).contains(&periods))
        };
        let sound = [
            &self.lender_label,
            &self.price_source,
            &self.payment_source,
            &self.loans_source,
            &self.law_source,
        ]
        .into_iter()
        .all(|text| !text.trim().is_empty())
            && self.price_usd > 0
            && self.payment_usd > 0
            && self.interest_billionths < 1_000_000_000
            && steps(self.late_periods, LATE_STEPS)
            && steps(self.redeem_periods, REDEEM_STEPS)
            && steps(self.long_redeem_periods, REDEEM_STEPS)
            && self.redeem_periods <= self.long_redeem_periods
            && self.mostly_owed_bps < 10_000
            && self.loans.values().all(|row| {
                row.share_bps <= 10_000
                    && row.soonest > 0
                    && row.soonest <= row.latest
                    && row.latest <= self.term_periods
            });
        sound.then(|| GameOwnedHomes {
            lender_label: self.lender_label,
            price: dollars(self.price_usd),
            payment: dollars(self.payment_usd),
            term_periods: self.term_periods,
            terms: HomeLoanTerms {
                rate: self.interest_billionths,
                late_periods: self.late_periods,
                redeem_periods: self.redeem_periods,
                long_redeem_periods: self.long_redeem_periods,
                mostly_owed_bps: self.mostly_owed_bps,
            },
            loans: self.loans,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLandlord {
    key: String,
    label: String,
    company: bool,
    mortgaged: bool,
    homes: u64,
    rent_usd: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPool {
    key: String,
    label: String,
    company: bool,
    mortgaged: bool,
    share_bps: u64,
}

/// A landlord's key is part of its node's name: lower-case words joined by hyphens.
pub(super) fn key(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 48
        && text.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn dollars(amount: u64) -> Currency {
    Currency::from_micro_units(i128::from(amount) * 1_000_000)
}

impl From<RawLandlord> for GameLandlord {
    fn from(row: RawLandlord) -> Self {
        Self {
            key: row.key,
            label: row.label,
            company: row.company,
            mortgaged: row.mortgaged,
            homes: row.homes,
            rent: dollars(row.rent_usd),
        }
    }
}

impl From<RawPool> for GameLandlordPool {
    fn from(row: RawPool) -> Self {
        Self {
            key: row.key,
            label: row.label,
            company: row.company,
            mortgaged: row.mortgaged,
            share_bps: row.share_bps,
        }
    }
}

impl RawHomes {
    /// The table admitted: its figures in range, its shares whole, its landlords' keys apart.
    pub(super) fn admit(self) -> Result<GameHomesPolicy, Error> {
        let refused = || Error::Profile("homes".into());
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let county = CountyGeoid::try_from(self.county.as_str()).map_err(|_| Error::Location)?;
        let sources = [
            &self.renters_source,
            &self.rent_source,
            &self.mortgage_source,
            &self.removals_source,
        ];
        let shares = [
            self.empty_bps,
            self.mortgage_bps,
            self.rent_share_bps,
            self.catch_up_bps,
            self.strike_cut_bps,
        ];
        let keys: BTreeSet<&str> = self
            .landlord
            .iter()
            .map(|row| row.key.as_str())
            .chain(self.pool.iter().map(|row| row.key.as_str()))
            .collect();
        let sound = sources.iter().all(|text| !text.trim().is_empty())
            && shares.into_iter().all(|share| share < 10_000)
            && self.renters_bps.values().all(|share| *share <= 10_000)
            && self.rent_usd > self.floor_rent_usd
            && self.court_periods > 0
            && self.lender_periods > 0
            && self.meeting_homes > 0
            && self.officer_hours > 0
            && self
                .landlord
                .iter()
                .map(|row| &row.label)
                .chain(self.pool.iter().map(|row| &row.label))
                .all(|text| !text.trim().is_empty() && text.len() <= 64)
            && keys.len() == self.landlord.len() + self.pool.len()
            && keys.iter().all(|text| key(text))
            && self
                .landlord
                .iter()
                .all(|row| row.homes > 0 && row.rent_usd >= self.floor_rent_usd)
            && self.pool.iter().map(|row| row.share_bps).sum::<u64>() == 10_000;
        if !sound {
            return Err(refused());
        }
        let owned = self.owned.admit().ok_or_else(refused)?;
        let without = self.without.admit().ok_or_else(refused)?;
        if !owned
            .loans
            .keys()
            .chain(without.groups_bps.keys())
            .all(|label| self.renters_bps.contains_key(label))
        {
            return Err(refused());
        }
        Ok(GameHomesPolicy {
            owned,
            county,
            renters_bps: self.renters_bps,
            rent: dollars(self.rent_usd),
            floor_rent: dollars(self.floor_rent_usd),
            empty_bps: self.empty_bps,
            mortgage_bps: self.mortgage_bps,
            reserve_periods: self.reserve_periods,
            terms: HomesTerms {
                removals: self.removals_a_period,
                rent_share_bps: self.rent_share_bps,
                catch_up_bps: self.catch_up_bps,
                strike_cut_bps: self.strike_cut_bps,
                court_periods: self.court_periods,
                lender_periods: self.lender_periods,
                meeting_homes: self.meeting_homes,
                officer_hours: self.officer_hours,
                neighbor_hours: self.neighbor_hours,
                after: without.terms,
            },
            without,
            landlords: self.landlord.into_iter().map(GameLandlord::from).collect(),
            pools: self.pool.into_iter().map(GameLandlordPool::from).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = r#"
evidence_class = "Designed"
county = "26163"
renters_bps = { earning-owner = 1100 }
renters_source = "a source"
rent_usd = 801
rent_source = "a source"
floor_rent_usd = 230
empty_bps = 600
mortgage_bps = 8000
mortgage_source = "a source"
reserve_periods = 2
removals_a_period = 1450
removals_source = "a source"
rent_share_bps = 5000
catch_up_bps = 5000
strike_cut_bps = 1000
court_periods = 3
lender_periods = 3
meeting_homes = 12
officer_hours = 4
neighbor_hours = 2
landlord = [
    { key = "linwood-avenue", label = "Linwood", company = true, mortgaged = true, homes = 48, rent_usd = 780 },
]
pool = [
    { key = "companies", label = "Other companies", company = true, mortgaged = true, share_bps = 6000 },
    { key = "owners", label = "Other owners", company = false, mortgaged = false, share_bps = 4000 },
]
[owned]
lender_label = "The lenders"
price_usd = 178500
price_source = "a source"
payment_usd = 871
payment_source = "a source"
loans = { earning-owner = { share_bps = 6800, soonest = 1, latest = 312 } }
loans_source = "a source"
interest_billionths = 3021534
term_periods = 390
late_periods = 5
redeem_periods = 7
long_redeem_periods = 13
mostly_owed_bps = 6667
law_source = "a source"
[without]
closed_bps = 4900
record_periods = 91
record_source = "a source"
moves_bps = 2340
moves_source = "a source"
shelter_bps = 340
shelter_source = "a source"
host_hours = 10
hours_lost = 20
spread_bps = [5, 73, 355, 995, 3218, 5695, 9088]
spread_source = "a source"
staying = 16600
sheltered = 1904
outside = 224
other_causes_bps = 5000
other_causes_source = "a source"
groups_bps = { earning-owner = 10000 }
count_source = "a source"
"#;

    fn admitted(table: &str) -> Result<GameHomesPolicy, Error> {
        let raw: RawHomes = toml::from_str(table).expect("the table's shape");
        raw.admit()
    }

    #[test]
    fn a_table_of_homes_admits_its_landlords_in_whole_money() {
        let policy = admitted(TABLE).expect("the table is sound");
        assert_eq!(policy.rent, Currency::from_micro_units(801_000_000));
        assert_eq!(policy.landlords[0].homes, 48);
        assert_eq!(policy.terms.meeting_homes, 12);
        assert_eq!(policy.pools.len(), 2);
        assert_eq!(
            policy.owned.price,
            Currency::from_micro_units(178_500_000_000)
        );
        assert_eq!(policy.owned.loans["earning-owner"].latest, 312);
    }

    #[test]
    fn a_table_that_does_not_add_up_is_refused() {
        for (sound, broken) in [
            // The pools hold every home the named landlords do not.
            ("share_bps = 4000", "share_bps = 3999"),
            // Two landlords would be one node.
            ("key = \"owners\"", "key = \"companies\""),
            ("key = \"owners\"", "key = \"Owners \""),
            ("label = \"Linwood\"", "label = \" \""),
            // Nobody lets below what a home costs to keep.
            ("rent_usd = 780", "rent_usd = 200"),
            ("lender_periods = 3", "lender_periods = 0"),
            ("\nrent_source = \"a source\"", "\nrent_source = \"\""),
            // Loans of a group that rents and owns nothing here, one that ends before it can, and a law past its steps.
            ("loans = { earning-owner", "loans = { earning-tenant"),
            ("soonest = 1,", "soonest = 313,"),
            ("late_periods = 5", "late_periods = 7"),
            ("law_source = \"a source\"", "law_source = \"\""),
            // A group without homes here, a spread that falls as rents rise.
            (
                "groups_bps = { earning-owner",
                "groups_bps = { earning-tenant",
            ),
            ("[5, 73, 355", "[5, 73, 35"),
            ("record_periods = 91", "record_periods = 0"),
            (
                "evidence_class = \"Designed\"",
                "evidence_class = \"Observed\"",
            ),
        ] {
            assert_eq!(TABLE.matches(sound).count(), 1, "{sound}");
            assert!(admitted(&TABLE.replace(sound, broken)).is_err(), "{broken}");
        }
    }
}
