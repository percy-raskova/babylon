//! Measure policy effects on one fixed campaign. This experiment is never
//! called from a game or from a normal test run.
use super::{advance, money, reopen, Report};
use crate::economic_catalog::{self, CapturedEconomicCatalog, EconomicOpening};
use crate::identity::CampaignId;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, DebtOrder, PublicAccountId, PublicTransferTreatment, SiteId,
};
use babylon_tick::material_world::{
    state_tree_turn::force_budget_paid, MaterialTickReceipts, MaterialWorldRegister, PlaceMoves,
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) struct Trial {
    stage: String,
    wayne: BTreeSet<SiteId>,
    offices: BTreeMap<SiteId, QcewOwnership>,
}

#[derive(Default)]
struct Work {
    jobs: u64,
    reserve: u64,
    public_jobs: u64,
    empty: usize,
    empty_wayne: usize,
    empty_federal: usize,
    empty_state: usize,
    empty_local: usize,
    short: usize,
    short_wayne: usize,
    unfunded: u64,
}

impl Trial {
    fn new(stage: String, opening: &EconomicOpening) -> Self {
        assert!(matches!(
            stage.as_str(),
            "control" | "debt" | "hours" | "returns"
        ));
        let county: EconomicLocation = "county:26163".parse().expect("Wayne County");
        let mut wayne = BTreeSet::new();
        let mut offices = BTreeMap::new();
        let sites: BTreeMap<_, _> = opening.sites.iter().map(|s| (s.site_id, s)).collect();
        for site in &opening.sites {
            if site.location == county {
                wayne.insert(site.site_id);
            }
        }
        for grant in &opening.institutions.public_allocations {
            if grant.treatment != PublicTransferTreatment::ProviderOperatingGrant
                || grant.public_account == super::super::super::fund_account()
            {
                continue;
            }
            let AccountId::Site(id) = grant.recipient else {
                panic!("grant requires an office")
            };
            let seed = sites[&id];
            if matches!(seed.location, EconomicLocation::County(_)) {
                assert_eq!(seed.function, EconomicFunction::PublicProvisioning);
                let owner = super::super::owner(seed).expect("domestic office");
                assert!(offices.insert(id, owner).is_none());
            }
        }
        // The roster trial found 958 domestic placements. Overlapping national
        // grant rows must not count the same office twice.
        assert_eq!(offices.len(), 958);
        assert!(!wayne.is_empty());
        Self {
            stage,
            wayne,
            offices,
        }
    }

    pub(super) fn cap(&self) -> bool {
        matches!(self.stage.as_str(), "hours" | "returns")
    }

    fn work(&self, next: &MaterialWorldRegister, receipts: &MaterialTickReceipts) -> Work {
        let mut work = Work::default();
        let moves = PlaceMoves::new(&receipts.adjustments).expect("workplace adjustments");
        for row in &receipts.staffing_members {
            if self.wayne.contains(&row.site_id) {
                let (jobs, reserve) = moves.closing(row).expect("count at the destination");
                work.jobs += jobs;
                work.reserve += reserve;
                if self.offices.contains_key(&row.site_id) {
                    work.public_jobs += jobs;
                }
            }
        }
        let ledger = &money(next).book;
        for (&site, &owner) in &self.offices {
            let cash = ledger
                .cash(AccountId::Site(site))
                .expect("office account")
                .micro_units();
            if cash == 0 {
                work.empty += 1;
                work.empty_wayne += usize::from(self.wayne.contains(&site));
                match owner {
                    QcewOwnership::FederalGovernment => work.empty_federal += 1,
                    QcewOwnership::StateGovernment => work.empty_state += 1,
                    QcewOwnership::LocalGovernment => work.empty_local += 1,
                    QcewOwnership::Private => panic!("private office"),
                }
            }
        }
        let mut short = BTreeSet::new();
        for row in &receipts.labor_use {
            if self.offices.contains_key(&row.site_id) && row.unfunded_hours > 0 {
                short.insert(row.site_id);
                work.unfunded += row.unfunded_hours;
            }
        }
        work.short = short.len();
        work.short_wayne = self.wayne.intersection(&short).count();
        work
    }

    pub(super) fn record(
        &self,
        frame: &MaterialWorldRegister,
        next: &MaterialWorldRegister,
        receipts: &MaterialTickReceipts,
        report: &Report,
    ) {
        let stage = &self.stage;
        let period = receipts.resolve_tick;
        let pd = next.city_pd().expect("City PD");
        let county = PublicAccountId::from_bytes(pd.config.public_account_id);
        let prior = money(frame)
            .financial
            .debt_books
            .iter()
            .find(|b| b.public_account() == county)
            .expect("county opening debt");
        let book = money(next)
            .financial
            .debt_books
            .iter()
            .find(|b| b.public_account() == county)
            .expect("county debt");
        let service = book.last;
        let creditors = u8::from(prior.protects == DebtOrder::Creditors);
        let force_hours = force_budget_paid(&pd.config, pd.paid_share(next.state()))
            .expect("police budget")
            .hours;
        let full_hours = force_budget_paid(&pd.config, None)
            .expect("full force")
            .hours;
        let (grant, asked) = report.police_grant;
        let (funded, shift) = report.office_hours;
        let grant_hours = force_budget_paid(&pd.config, book.force_share())
            .expect("grant only")
            .hours;
        let work = self.work(next, receipts);
        let mut provider = 0;
        let mut returned = 0;
        let mut received = 0;
        for line in &receipts.public_budgets {
            let paid = line.paid.micro_units();
            match line.treatment {
                PublicTransferTreatment::ProviderOperatingGrant
                    if line.public_account == county =>
                {
                    provider += paid;
                }
                PublicTransferTreatment::FederalGrantReturn
                | PublicTransferTreatment::StateGrantReturn => {
                    if line.public_account == county {
                        returned += paid;
                    }
                    if line.recipient == AccountId::Public(county) {
                        received += paid;
                    }
                }
                _ => {}
            }
        }
        if period == 1 {
            assert!(work.jobs > 0);
        }
        if stage != "returns" {
            assert_eq!((report.federal, report.state), (0, 0));
        }
        eprintln!(concat!(
            "CITY85 stage={} period={} creditors={} service_due={} service_paid={} ",
            "grant={} asked={} funded={} shift={} grant_hours={} force_hours={} full_hours={} ",
            "county_cash={} county_debt={} county_providers={} county_returned={} county_received={} ",
            "jobs={} reserve={} public_jobs={} empty={} empty_wayne={} empty_federal={} empty_state={} empty_local={} ",
            "short={} short_wayne={} unfunded={} federal={} state={} fund_paid={} fund_cash={} ",
            "support={} providers={} public_cash={} debt={} sold={} interest={} repaid={} conserved={}"
        ),
        stage,period,creditors,service.service_due.micro_units(),service.service_paid.micro_units(),
        grant,asked,funded,shift,grant_hours,force_hours,full_hours,
        report.wayne_cash,report.wayne_debt,provider,returned,received,
        work.jobs,work.reserve,work.public_jobs,work.empty,work.empty_wayne,work.empty_federal,work.empty_state,work.empty_local,
        work.short,work.short_wayne,work.unfunded,report.federal,report.state,report.fund_paid,report.fund_cash,
        report.support,report.provider,report.public_cash,report.debt,report.sold,report.paid_interest,report.repaid,report.cash_and_reserves);
    }
}

#[test]
#[ignore = "85 national turns for one explicitly selected CI stage"]
fn national_city_budget_eighty_five_turns() {
    let stage = std::env::var("BABYLON_CITY85").expect("controlled comparison only");
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("national game");
    let trial = Trial::new(stage, captured.opening());
    let roster = super::super::capture(captured.opening()).expect("national grants");
    let foundation = captured
        .create_foundation(
            ReplaySessionId::try_from("national/grant-trial").expect("session"),
            ReplaySeed::new(319),
        )
        .expect("foundation");
    let mut live = foundation.into_session().expect("session");
    let opening = live.current_world_hash().expect("opening hash");
    eprintln!("\nCITY85_OPEN stage={} hash={opening:02x?}", trial.stage);
    if trial.stage == "returns" {
        live = live.with_grant_opening(roster.clone());
    }
    for period in 1..=85 {
        advance(&mut live, &roster, period, Some(&trial));
    }
    reopen(&live);
    eprintln!("CITY85_PASS stage={} turns=85", trial.stage);
}
