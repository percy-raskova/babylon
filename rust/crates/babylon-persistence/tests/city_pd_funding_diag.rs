//! Scratch diagnosis (not for merge): where City PD's money comes from on the adjusted national game, period by
//! period, in memory on the real tick. One JSON line a period to stdout, prefixed `DIAG `.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, OrganizationAccountId, PublicAccountId, PublicTransferTreatment,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::time::Instant;
use uuid::Uuid;

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("line");
    out.flush().expect("flush");
}

fn kind(account: AccountId) -> &'static str {
    match account {
        AccountId::Site(_) => "site",
        AccountId::Household(_) => "household",
        AccountId::Organization(_) => "organization",
        AccountId::Public(_) => "public",
        AccountId::Company(_) => "company",
    }
}

#[test]
#[ignore = "scratch diagnosis: about 45 s a period"]
fn city_pd_funding_by_period() {
    let periods: u64 = std::env::var("DIAG_PERIODS").map_or(30, |t| t.parse().expect("periods"));
    let name = std::env::var("DIAG_SESSION").unwrap_or_else(|_| "adjusted/tick-third".to_owned());
    let started = Instant::now();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign");
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from(name.as_str()).expect("session"),
            ReplaySeed::new(319),
        )
        .expect("foundation")
        .into_session()
        .expect("session");
    let config = live
        .material()
        .city_pd()
        .expect("City PD")
        .config
        .clone();
    let county = PublicAccountId::from_bytes(config.public_account_id);
    let agency_id = OrganizationAccountId::from_bytes(config.agency_account_id);
    let agency = AccountId::Organization(agency_id);
    let opening = {
        let CircuitAccounting::Monetary(e) = &live.material().state().accounting else {
            panic!("monetary")
        };
        let rows: Vec<_> = e
            .financial
            .public_allocations
            .iter()
            .filter(|r| r.public_account == county)
            .collect();
        let mut by: BTreeMap<String, (usize, i128)> = BTreeMap::new();
        let mut before_pd = 0_i128;
        let mut seen_pd = false;
        for r in &rows {
            let key = format!("p{}-{}-{:?}", r.priority, kind(r.recipient), r.treatment);
            let entry = by.entry(key).or_default();
            entry.0 += 1;
            entry.1 += r.amount_per_period.micro_units();
            if r.recipient == agency {
                seen_pd = true;
            } else if !seen_pd {
                before_pd += r.amount_per_period.micro_units();
            }
        }
        let budget = e
            .financial
            .public_budgets
            .iter()
            .find(|b| b.public_account == county)
            .expect("county budget");
        json!({
            "kind": "opening",
            "session": name,
            "visit_cost": config.visit_cost_micros,
            "appropriation": config.appropriation_micros,
            "payroll": config.payroll_micros,
            "county_cash": e.book.cash(AccountId::Public(county)).expect("cash").micro_units(),
            "county_cap": budget.period_cap.micro_units(),
            "county_floor": budget.cash_floor.micro_units(),
            "county_rule": format!("{:?}", budget.rule),
            "rows": by.iter().map(|(k, v)| json!([k, v.0, v.1.to_string()])).collect::<Vec<_>>(),
            "rows_before_pd": before_pd.to_string(),
            "agency_cash": e.book.cash(agency).expect("agency").micro_units(),
            "founded_s": started.elapsed().as_secs_f64(),
        })
    };
    say(&format!("DIAG {opening}"));
    for _ in 0..periods {
        let turn = Instant::now();
        let identity = live.graph_session().session_identity().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("organizer"),
            live.material().organizer_state().expect("state"),
            None,
            identity,
        )
        .expect("actions");
        let tick = live.prepare_advance(&actions).expect("prepare");
        let receipts =
            material_world::decode_material_receipts(tick.material().receipt_bytes()).expect("receipts");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("commit");
        let period = live.completed_tick();
        let mut paid_by: BTreeMap<String, (i128, i128)> = BTreeMap::new();
        let (mut requested, mut paid) = (0_i128, 0_i128);
        let mut pd_row = json!(null);
        for r in receipts.public_budgets.iter().filter(|r| r.public_account == county) {
            let key = format!("p{}-{}", r.priority, kind(r.recipient));
            let entry = paid_by.entry(key).or_default();
            entry.0 += r.requested.micro_units();
            entry.1 += r.paid.micro_units();
            requested += r.requested.micro_units();
            paid += r.paid.micro_units();
            if r.recipient == agency && r.treatment == PublicTransferTreatment::AgencyAppropriation {
                pd_row = json!({"requested": r.requested.micro_units().to_string(), "paid": r.paid.micro_units().to_string()});
            }
        }
        let taxes: i128 = receipts
            .taxes
            .iter()
            .filter(|r| r.public_recipient == county)
            .map(|r| r.collected.micro_units())
            .sum();
        let taxes_assessed: i128 = receipts
            .taxes
            .iter()
            .filter(|r| r.public_recipient == county)
            .map(|r| r.assessed.micro_units())
            .sum();
        let payouts: i128 = receipts
            .distributions
            .iter()
            .filter(|r| r.beneficiary == AccountId::Public(county))
            .map(|r| r.paid.micro_units())
            .sum::<i128>()
            + receipts
                .company_distributions
                .iter()
                .filter(|r| r.beneficiary == AccountId::Public(county))
                .map(|r| r.paid.micro_units())
                .sum::<i128>();
        let visits: i128 = receipts
            .agency_paid
            .iter()
            .filter(|r| r.agency == agency_id)
            .map(|r| r.wage.micro_units() * i128::from(r.hours))
            .sum();
        let capital = |row: &babylon_material_circuit::MemberLaborUseReceipt| {
            row.site_id.as_bytes()[..4] == [0xec, 0x08, 0xd0, 0x4a]
                && matches!(row.compensation, babylon_material_circuit::LaborCompensation::Wage(_))
        };
        let mut cg = [0_u64; 7];
        for row in receipts.member_labor_use.iter().filter(|row| capital(row)) {
            cg[0] += row.available_hours;
            cg[1] += row.planned_hours;
            cg[2] += row.attended_hours;
            cg[3] += row.unattended_hours;
            cg[4] += row.production_hours;
            cg[5] += row.idle_hours;
            cg[6] += 1;
        }
        let cg_income: Vec<String> = receipts
            .income
            .iter()
            .filter(|row| matches!(row.account, AccountId::Site(site) if site.as_bytes()[..4] == [0xec, 0x08, 0xd0, 0x4a]))
            .map(|row| format!("{:?}", row.statement.operating_income().map(|c| c.micro_units())))
            .collect();
        let CircuitAccounting::Monetary(e) = &live.material().state().accounting else {
            panic!("monetary")
        };
        let budget = e
            .financial
            .public_budgets
            .iter()
            .find(|b| b.public_account == county)
            .expect("county budget");
        let pd = live.material().city_pd().expect("City PD");
        let decision = pd
            .state
            .last_decision
            .as_ref()
            .map(|d| format!("{:?}", d.decision).chars().take(60).collect::<String>());
        let record = json!({
            "kind": "period",
            "period": period,
            "county_cash": e.book.cash(AccountId::Public(county)).expect("cash").micro_units().to_string(),
            "county_next_cap": budget.period_cap.micro_units().to_string(),
            "county_requested": requested.to_string(),
            "county_paid": paid.to_string(),
            "county_paid_by": paid_by.iter().map(|(k, v)| json!([k, v.0.to_string(), v.1.to_string()])).collect::<Vec<_>>(),
            "county_taxes": taxes.to_string(),
            "county_taxes_assessed": taxes_assessed.to_string(),
            "county_payouts": payouts.to_string(),
            "pd_row": pd_row,
            "pd_visits_paid": visits.to_string(),
            "agency_cash": e.book.cash(agency).expect("agency").micro_units().to_string(),
            "decision": decision,
            "cg_hours": {"available": cg[0], "planned": cg[1], "attended": cg[2], "unattended": cg[3], "production": cg[4], "idle": cg[5], "rows": cg[6]},
            "cg_income": cg_income,
            "seconds": turn.elapsed().as_secs_f64(),
        });
        say(&format!("DIAG {record}"));
    }
}
