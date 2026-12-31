//! The share market of a game's first close, as the save keeps it for both readers.
use super::support::DisposableTarget;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{CompanyPlant, JournalError, ShareLineKind};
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
    // It opens at the close of period 5: until then a line has books and no price.
    assert_eq!(market.history, []);
    assert_eq!(market.index_members, 100);
    let companies = market
        .lines
        .iter()
        .filter(|line| matches!(line.kind, ShareLineKind::Company(_)))
        .count();
    assert_eq!((companies, market.lines.len()), (177, 189));
    // Whole hours: some 120 million people work at the country's companies, about 160 hours each.
    let hours: u64 = market
        .lines
        .iter()
        .filter(|line| matches!(line.kind, ShareLineKind::Company(_)))
        .map(|line| line.crew_hours)
        .sum();
    assert!(
        (10_000_000_000..40_000_000_000).contains(&hours),
        "{hours} hours at the companies"
    );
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
    assert_eq!(
        known.company_plants_for_frame(campaign, 1, frame, first),
        Err(JournalError::Authority)
    );
    sums_hold(observer, campaign, source);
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

/// Every company of a written-down period is the sum of its plants, to the millionth of a dollar: its profit, its price
/// and, but for its own cash, its books. Its own statement has less by what its plants made on goods still inside the
/// company, and more by what the company took in itself. The index moves by the sum of what each of its companies gave
/// it, and a price by the sum of what moved it. Every company has owners.
pub(super) fn sums_hold(
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    source: &IdentifiedMaterialTick,
) {
    let period = source.resolve_tick();
    let [foundation, hash] = digests(source);
    let frame = (foundation.as_str(), hash.as_str());
    let market = observer
        .share_market_for_frame(campaign, period, frame)
        .expect("the market is written down")
        .expect("the national game has a share market");
    let (mut inside, mut lenders) = (0, 0);
    for line in &market.lines {
        let plants = observer
            .company_plants_for_frame(campaign, period, frame, line.kind)
            .expect("the company's plants");
        let owners = observer
            .company_owners_for_frame(campaign, period, frame, line.kind)
            .expect("the company's owners");
        assert_eq!(
            line.moved.change(),
            line.price_before.map_or(0, |before| line.price - before),
            "{}",
            line.name
        );
        let Some(turn) = line.turn else {
            assert_eq!((plants.len(), owners.len()), (0, 0), "{}", line.name);
            continue;
        };
        // A plant finds the way back to the company it was found by.
        for plant in [plants.first(), plants.last()].into_iter().flatten() {
            let company =
                observer.company_of_plant_for_frame(campaign, period, frame, &plant.site_id);
            assert_eq!(company, Ok(Some(line.kind)), "{}", line.name);
        }
        let sum = |of: fn(&CompanyPlant) -> i128| plants.iter().map(of).sum::<i128>();
        assert_eq!(sum(|plant| plant.profit), line.profit, "{}", line.name);
        assert_eq!(sum(|plant| plant.price), line.price, "{}", line.name);
        assert!(sum(|plant| plant.books) <= line.books, "{}", line.name);
        assert_eq!(
            turn.profit + turn.inside - turn.own,
            line.profit,
            "{}",
            line.name
        );
        assert!(turn.own >= 0, "{}", line.name);
        lenders += usize::from(turn.own > 0);
        assert!(!plants.is_empty() && !owners.is_empty(), "{}", line.name);
        assert!(owners
            .iter()
            .all(|owner| owner.weight > 0 && owner.groups > 0));
        inside += turn.inside.abs();
    }
    assert_eq!(lenders, 1, "one company lends to the landlords");
    // What the shares cost over the places is what they cost in all.
    let places = observer
        .share_places_for_frame(campaign, period, frame)
        .expect("the market by place");
    assert_eq!(
        places.iter().map(|place| place.price).sum::<i128>(),
        market.lines.iter().map(|line| line.price).sum::<i128>()
    );
    let given: i64 = market.lines.iter().filter_map(|line| line.points).sum();
    let index = |at: usize| {
        market
            .history
            .iter()
            .rev()
            .nth(at)
            .map_or(0, |row| i64::try_from(row.index).expect("an index"))
    };
    let counted = market.lines.iter().filter(|line| line.points.is_some());
    if market.history.len() > 1 {
        assert_eq!(index(0) - index(1), given);
        assert_eq!(counted.count(), market.index_members);
    } else {
        assert_eq!((counted.count(), given), (0, 0));
    }
    println!(
        "SUMS {period}: all hold; {inside} millionths of a dollar made or given back inside the companies"
    );
}
