//! The page of the county's government in a play of the game that keeps no store.
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_persistence::national_economy::government::{
    self, CountyGovernmentPage, CountyLedgerPage, GovernmentReader, GovernmentSources,
};
use babylon_tick::material_replay::MaterialReplaySession;

type Live = MaterialReplaySession<HypergraphStore>;

/// The page of the county's government as the full reader holds it at the session's close. The
/// county's ledger is not read here (the reader that reads it is the crate's own); the debt line
/// reads the county's debt book instead.
pub fn page(live: &Live) -> Option<CountyGovernmentPage> {
    let terms = live.county_government()?;
    let county = live.material().county_review()?;
    government::county_government_page(
        &GovernmentSources {
            terms,
            government: county.state().government.as_ref(),
            crews: &county.config().crews,
            period: live.material().completed_tick(),
            ledger: CountyLedgerPage {
                cash_micros: 0,
                spending_limit_micros: 0,
                spending: None,
                lines: Vec::new(),
                debt: None,
            },
            book: live
                .material()
                .organizer_state()
                .and_then(|state| state.election.clone()),
            home_seat: live
                .material()
                .organizer_config()
                .and_then(|config| config.election.as_ref())
                .map(|election| election.home_seat),
        },
        &GovernmentReader::Full,
    )
    .map_err(|error| println!("ELECTION PAGE REFUSED: {error}"))
    .ok()
}
