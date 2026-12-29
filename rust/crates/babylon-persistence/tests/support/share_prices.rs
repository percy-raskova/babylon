//! The share market of each close of a long game, printed for a table, and a digest of all the rest of the state,
//! which two games that differ by the market alone share.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::ForeignCounterpart;
use babylon_material_circuit::{
    CircuitAccounting, CompanyId, HouseholdTimeAccounting, ShareLine, ShareLineId, ShareMarket,
    ShareMarketTerms,
};
use babylon_persistence::national_economy::companies::{CensusDivision, CompanyBand, CompanyKey};
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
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
        }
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
        self.say_market(terms, market, period);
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
