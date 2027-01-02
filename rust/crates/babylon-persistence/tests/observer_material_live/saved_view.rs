//! A saved full view answers every page as the save itself does.
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{
    FrameEvidence, ObserverEconomyReader, ObserverVisibility, SavedViews,
};
use babylon_persistence::qualification_audit::policy;
use postgres::Config;
use std::num::NonZero;

pub(super) fn reads_as_the_save_does(
    views: &SavedViews,
    config: &Config,
    campaign: CampaignId,
    period: u64,
) {
    let reader = ObserverEconomyReader::connect(config, ObserverVisibility::FullObserver)
        .expect("confined observer");
    let mut cursor = None;
    let mut snapshot = reader
        .snapshot_with_cursor(campaign, period, &mut cursor)
        .expect("the period reads from the save");
    let view = reader
        .saved_view(views, campaign, period)
        .expect("a sound file")
        .unwrap_or_else(|| panic!("nobody saved the view of period {period}"));
    assert_eq!(
        view.evidence,
        snapshot.production_evidence_digest().expect("evidence")
    );
    assert!(view.snapshot == snapshot, "the saved view is the read one");

    let digest = |hex: &str| policy::canonical_digest(hex).expect("a digest");
    let foundation = digest(&snapshot.foundation_digest);
    let tick_hash = digest(snapshot.tick_content_hash.as_deref().expect("a period"));
    let cursor = cursor.expect("the period's evidence");
    let [save, saved] = [
        FrameEvidence::Cursor(&cursor),
        FrameEvidence::Saved(&view.readings),
    ];
    let production = snapshot.production.as_ref().expect("production");
    // Each site and household is read twice, once from the save, so the machine's cores share them.
    at_once(&production.sites, |site| {
        let site = SiteId::from_bytes(digest(&site.id));
        assert_eq!(
            saved.site_procurement_for_frame(campaign, period, site, foundation, tick_hash),
            save.site_procurement_for_frame(campaign, period, site, foundation, tick_hash)
        );
        assert_eq!(
            saved.site_bills_for_frame(campaign, period, site, foundation, tick_hash),
            save.site_bills_for_frame(campaign, period, site, foundation, tick_hash)
        );
        assert_eq!(
            saved.site_money_use_for_frame(campaign, period, site, foundation, tick_hash),
            save.site_money_use_for_frame(campaign, period, site, foundation, tick_hash)
        );
        assert_eq!(
            saved.site_company_decision_for_frame(campaign, period, site, foundation, tick_hash),
            save.site_company_decision_for_frame(campaign, period, site, foundation, tick_hash)
        );
    });
    at_once(&production.household_accounts, |household| {
        let household = FinalDemandPrincipalId::from_bytes(digest(&household.demand_principal_id));
        assert_eq!(
            saved.household_period_for_frame(campaign, period, household, foundation, tick_hash),
            save.household_period_for_frame(campaign, period, household, foundation, tick_hash)
        );
    });
    let county = CountyGeoid::try_from("26163").expect("a county");
    assert_eq!(
        saved.county_day_for_frame(campaign, period, county, foundation, tick_hash),
        save.county_day_for_frame(campaign, period, county, foundation, tick_hash)
    );
    assert_eq!(
        saved.all_bills_for_frame(campaign, period, foundation, tick_hash),
        save.all_bills_for_frame(campaign, period, foundation, tick_hash)
    );
    assert_eq!(
        view.readings.companies().expect("companies"),
        reader.company_opening_statements(campaign).ok()
    );
    let absent = SiteId::from_bytes([0; 32]);
    assert!(saved
        .site_bills_for_frame(campaign, period, absent, foundation, tick_hash)
        .is_err());
    assert!(saved
        .all_bills_for_frame(campaign, period + 1, foundation, tick_hash)
        .is_err());
}

/// Checks every row, on as many threads as the machine has cores. A row that fails ends the test.
fn at_once<T: Sync>(rows: &[T], check: impl Fn(&T) + Sync) {
    let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
    std::thread::scope(|scope| {
        for part in rows.chunks(rows.len().div_ceil(cores).max(1)) {
            scope.spawn(|| part.iter().for_each(&check));
        }
    });
}
