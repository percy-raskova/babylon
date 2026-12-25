//! What a game needs to store its own records is all in the founding it plays from.
use super::handover::RecordsCarry;
use super::JournalFounding;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use uuid::Uuid;

#[test]
fn the_shipped_national_founding_gives_the_records_all_they_go_on_from() {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0465_0000_0007));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("records/national-founding").expect("a session name"),
        ReplaySeed::new(465),
    )
    .expect("the national game builds its founding");
    let founding = JournalFounding::before_play(&foundation).expect("the founding's own part");
    assert!(founding.companies.is_some() && !founding.sites.is_empty());
    RecordsCarry::at_founding(&foundation).expect("the first period has a start");
}
