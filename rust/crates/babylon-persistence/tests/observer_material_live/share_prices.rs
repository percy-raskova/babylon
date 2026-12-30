//! The share market of a game's first close, as the save keeps it for both readers.
use super::support::DisposableTarget;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{JournalError, ShareLineKind};
use babylon_persistence::observer_reader::{ObserverEconomyReader, ObserverVisibility};
use babylon_tick::material_replay::IdentifiedMaterialTick;

/// The observer's world is played without the rules of the game, and none of its companies has shares.
pub(super) fn none_in_the_observers_world(
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    source: &IdentifiedMaterialTick,
) {
    let [foundation, hash] = digests(source);
    let frame = (foundation.as_str(), hash.as_str());
    assert_eq!(
        observer.share_market_for_frame(campaign, 1, frame),
        Ok(None)
    );
    assert_eq!(
        observer.share_places_for_frame(campaign, 1, frame),
        Ok(Vec::new())
    );
}

fn digests(source: &IdentifiedMaterialTick) -> [String; 2] {
    [
        source.foundation_digest(),
        *source.tick_content_hash().as_bytes(),
    ]
    .map(super::identity_hex)
}

/// The papers print the market, so the organization's reader reads what the full one does; only the full one reads
/// it by place, where the lines' books come to the same sum.
pub(super) fn national(
    target: &mut DisposableTarget,
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    source: &IdentifiedMaterialTick,
) {
    let [foundation, hash] = digests(source);
    let frame = (foundation.as_str(), hash.as_str());
    let config = target.login("babylon_reader", "shareprices");
    let known = ObserverEconomyReader::connect(&config, ObserverVisibility::KnownPreview)
        .expect("the preview target is bounded");
    let market = known
        .share_market_for_frame(campaign, 1, frame)
        .expect("the printed market")
        .expect("the national game has a share market");
    assert_eq!(
        observer.share_market_for_frame(campaign, 1, frame),
        Ok(Some(market.clone()))
    );
    // It opens at the close of period 3: until then a line has books and no price.
    assert_eq!(market.history, []);
    assert_eq!(market.index_members, 100);
    let companies = market
        .lines
        .iter()
        .filter(|line| matches!(line.kind, ShareLineKind::Company(_)))
        .count();
    assert_eq!((companies, market.lines.len()), (121, 133));
    for line in &market.lines {
        assert_eq!(
            (line.price, line.price_before, line.reason),
            (0, None, None)
        );
        assert_eq!(
            line.turn.is_some(),
            matches!(line.kind, ShareLineKind::Company(_)),
            "{}",
            line.name
        );
    }
    let first = market.lines[0].kind;
    assert_eq!(
        known.share_prices_for_frame(campaign, 1, frame, first),
        Ok(Vec::new())
    );
    let places = observer
        .share_places_for_frame(campaign, 1, frame)
        .expect("the market by place");
    assert!(places.windows(2).all(|pair| pair[0].place != pair[1].place));
    let own_cash_aside: i128 = places.iter().map(|place| place.books).sum();
    let books: i128 = market.lines.iter().map(|line| line.books).sum();
    assert!(own_cash_aside > 0 && own_cash_aside <= books);
    assert_eq!(
        known.share_places_for_frame(campaign, 1, frame),
        Err(JournalError::Authority)
    );
    let stale = (foundation.as_str(), foundation.as_str());
    assert_eq!(
        known.share_market_for_frame(campaign, 1, stale),
        Err(JournalError::SourceChanged)
    );
    assert_eq!(
        known.share_market_for_frame(campaign, 2, frame),
        Err(JournalError::CoverageAbsent)
    );
}
