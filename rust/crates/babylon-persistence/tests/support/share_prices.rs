//! The share market of each close of a long game, printed for a table, and a digest of all the rest of the state,
//! which two games that differ by the market alone share.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CompanyId, HouseholdTimeAccounting, LinePlant, OwnershipClaim,
    ShareLine, ShareLineId, ShareMarket, ShareMarketTerms, SiteId, MARKET_YEAR_PERIODS,
};
use babylon_persistence::national_economy::companies::{CensusDivision, CompanyBand, CompanyKey};
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::MaterialTickReceipts;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::{Result, Write};

const FUNCTIONS: [&str; 12] = [
    "food",
    "extraction",
    "energy_utilities",
    "manufacturing",
    "capital_goods",
    "construction_housing",
    "distribution_transport",
    "household_services",
    "business_services",
    "public_provisioning",
    "consumer_goods",
    "leisure_hospitality",
];

/// The names of the market's lines and what the last close left of them.
pub struct SharePrices {
    names: BTreeMap<ShareLineId, String>,
    before: BTreeMap<ShareLineId, ShareLine>,
    /// The market of the last close, for the index.
    last: Option<ShareMarket>,
    /// What each workplace sold, spent and otherwise gained in the period, from its own statement.
    plants: BTreeMap<SiteId, [Currency; 3]>,
}

/// The line's part of an amount of the plant's.
fn of_plant(plant: LinePlant, amount: Currency) -> i128 {
    amount.micro_units() * i128::from(plant.shares) / i128::from(plant.of)
}

struct Hashed(Sha256);

impl Write for Hashed {
    fn write_str(&mut self, text: &str) -> Result {
        self.0.update(text.as_bytes());
        Ok(())
    }
}

impl SharePrices {
    pub fn read() -> Self {
        let mut names = BTreeMap::new();
        for function in FUNCTIONS
            .into_iter()
            .filter_map(EconomicFunction::from_source_key)
        {
            let bands = [CompanyBand::FirstNational, CompanyBand::SecondNational]
                .into_iter()
                .chain(CensusDivision::ALL.into_iter().map(CompanyBand::Regional));
            for band in bands {
                let key = CompanyKey {
                    function,
                    band,
                    experiment_partition: None,
                };
                let id = CompanyId::from_bytes(key.identity());
                names.insert(ShareLineId::Company(id), key.label());
            }
        }
        for region in ForeignCounterpart::ALL {
            let name = format!("US-held plants in {}", region.as_str());
            names.insert(
                ShareLineId::PlantsAbroad(labour_access::region_lane(region)),
                name,
            );
        }
        Self {
            names,
            before: BTreeMap::new(),
            last: None,
            plants: BTreeMap::new(),
        }
    }

    /// Take the statement that each workplace made up over the period.
    pub fn hear(&mut self, receipts: &MaterialTickReceipts) {
        self.plants = receipts
            .income
            .iter()
            .filter_map(|row| {
                let AccountId::Site(site) = row.account else {
                    return None;
                };
                let of = |amount: std::result::Result<Currency, _>| amount.expect("a statement");
                let sales = row.statement.sales;
                let operating = of(row.statement.operating_income());
                let less = |a: Currency, b: Currency| {
                    Currency::from_micro_units(a.micro_units() - b.micro_units())
                };
                Some((
                    site,
                    [
                        sales,
                        less(sales, operating),
                        less(row.net_income, operating),
                    ],
                ))
            })
            .collect();
    }

    /// Two sums hold at every close, and the game stops where one does not. What a line sold, spent and otherwise
    /// gained is the sum of what its plants did, by their own statements: its yearly pace is recomputed here from
    /// those sums. And the index moves by the sum of what each company of it gave.
    fn sums_hold(
        &self,
        terms: &ShareMarketTerms,
        market: &ShareMarket,
        ownership: &[OwnershipClaim],
        period: u64,
    ) {
        let plants = babylon_material_circuit::line_plants(terms, ownership).expect("the plants");
        let year = i128::from(MARKET_YEAR_PERIODS);
        // The record begins with the third close before prices open: those before it stand for themselves alone.
        let begins = (terms.opens_at + 1).saturating_sub(3).max(1);
        let closes = (period + 1).saturating_sub(begins);
        let counted = i128::from(closes.clamp(1, MARKET_YEAR_PERIODS));
        let mut widest = 0;
        for line in &market.lines {
            let held = self.before.get(&line.id).map_or([0; 3], |line| {
                [line.pace.sales, line.pace.costs, line.pace.other].map(Currency::micro_units)
            });
            let sums = plants[&line.id].iter().fold([0_i128; 3], |sum, plant| {
                let part = |at: usize| of_plant(*plant, self.plants[&plant.site][at]);
                [sum[0] + part(0), sum[1] + part(1), sum[2] + part(2)]
            });
            let found = [line.pace.sales, line.pace.costs, line.pace.other];
            for ((held, sum), found) in held.into_iter().zip(sums).zip(found) {
                let expected = held + (sum * year - held) / counted;
                widest = widest.max((found.micro_units() - expected).abs());
            }
        }
        let given: i64 =
            babylon_material_circuit::index_points(terms, self.last.as_ref(), &market.lines)
                .expect("the points")
                .into_iter()
                .map(|(_, part)| part)
                .sum();
        let was = self.last.as_ref().map_or(0, |market| market.index);
        let index = if was == 0 {
            0
        } else {
            i128::from(market.index) - i128::from(was) - i128::from(given)
        };
        println!("SHARE-SUMS {period}: a line's results lie at most {widest} millionths of a dollar a year from the sum of its plants'; the index lies {index} millionths of a point from the sum of its companies'");
        assert_eq!((widest, index), (0, 0), "both sums hold");
    }

    /// Print the market after the close of `period`, and the digest of the state without it.
    pub fn say(&mut self, live: &MaterialReplaySession<HypergraphStore>, period: u64) {
        let mut state = live.material().state().clone();
        if let CircuitAccounting::Monetary(economy) = &mut state.accounting {
            economy.financial.share_market = None;
            // A gift of time is named by the rule file's own digest, and the two games read two rule files. The
            // names also put the gifts in order.
            if let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time {
                for row in &mut book.contributions {
                    row.contribution.use_id = [0; 32];
                }
                book.contributions
                    .sort_by_cached_key(|row| format!("{row:?}"));
            }
        }
        let mut hashed = Hashed(Sha256::new());
        write!(hashed, "{state:?}").expect("a digest takes any text");
        println!("GAME-DIGEST {period} {:x?}", &hashed.0.finalize()[..8]);
        let Some(market) = live.material().state().share_market() else {
            return;
        };
        let terms = live
            .catalog()
            .market_clearing
            .as_ref()
            .and_then(|policy| policy.share_market.as_ref())
            .expect("a market has its terms");
        if let CircuitAccounting::Monetary(economy) = &live.material().state().accounting {
            self.sums_hold(terms, market, &economy.financial.ownership, period);
        }
        self.say_market(terms, market, period);
        self.last = Some(market.clone());
    }

    fn say_market(&mut self, terms: &ShareMarketTerms, market: &ShareMarket, period: u64) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a printed figure in billions of dollars"
        )]
        let billions = |micros: i128| micros as f64 / 1e15;
        println!(
            "SHARES {period} index {}.{:02} value {:.1} lines {}",
            market.index / 1_000_000,
            market.index / 10_000 % 100,
            billions(
                market
                    .lines
                    .iter()
                    .map(|line| line.price.micro_units())
                    .sum()
            ),
            market.lines.len()
        );
        for line in &market.lines {
            let cause = self
                .before
                .get(&line.id)
                .map(|before| {
                    babylon_material_circuit::moved_by(terms, before, line).expect("a move")
                })
                .and_then(|moved| moved.cause)
                .map_or_else(|| "-".to_owned(), |cause| format!("{cause:?}"));
            println!(
                "SHARE\t{period}\t{}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{:.4}\t{cause}",
                self.names.get(&line.id).map_or("?", String::as_str),
                billions(line.price.micro_units()),
                billions(line.books.micro_units()),
                billions(line.pace.sales.micro_units()),
                billions(line.pace.costs.micro_units()),
                billions(line.pace.other.micro_units()),
                billions(line.remembered.micro_units()),
            );
            self.before.insert(line.id, line.clone());
        }
    }
}
