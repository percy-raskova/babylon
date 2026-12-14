//! "Police paid first, debt later" (the Director's card of 2026-12-14 07:37Z; ADR291, amended 2026-12-14): Wayne
//! county pays City PD's appropriation before its grants, so a county short of cash still pays its police. The
//! national game in memory on the real tick, adjusted session, no organizer commands.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, OrganizationAccountId, PublicAccountId, PublicTransferTreatment,
};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_practice_contract::CityPdDecision;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::io::Write as _;
use uuid::Uuid;

/// The national game's adjusted session, founded in memory.
fn adjusted_session() -> MaterialReplaySession<HypergraphStore> {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("adjusted/tick-third").expect("session"),
        ReplaySeed::new(319),
    )
    .expect("foundation")
    .into_session()
    .expect("session")
}

#[test]
fn wayne_orders_city_pd_ahead_of_every_grant() {
    let live = adjusted_session();
    let config = &live.material().city_pd().expect("City PD").config;
    let county = PublicAccountId::from_bytes(config.public_account_id);
    let agency =
        AccountId::Organization(OrganizationAccountId::from_bytes(config.agency_account_id));
    let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
        panic!("the national game keeps money");
    };
    let rows: Vec<_> = economy
        .financial
        .public_allocations
        .iter()
        .filter(|row| row.public_account == county)
        .collect();
    let first = rows.first().expect("Wayne has rows");
    assert_eq!(first.recipient, agency, "City PD's line comes first");
    assert_eq!(
        first.treatment,
        PublicTransferTreatment::AgencyAppropriation
    );
    let grants: Vec<_> = rows
        .iter()
        .filter(|row| row.treatment == PublicTransferTreatment::ProviderOperatingGrant)
        .collect();
    assert_ne!(grants.len(), 0, "Wayne pays grants");
    assert!(grants.iter().all(|row| row.priority > first.priority));
    assert_eq!(
        rows.iter()
            .filter(|row| row.priority == first.priority)
            .count(),
        1,
        "no other line shares the appropriation's priority"
    );
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}").expect("line");
    out.flush().expect("flush");
}

/// Thirty periods of the shipped game with no organizer commands. Before the amendment Wayne's cash fell below its
/// grants after period 25, City PD was paid nothing from period 26 and stopped visiting (`NoFunds`). Now each
/// period pays the appropriation in full, City PD decides a visit each period and pays one from period 2, and
/// in a period where the county cannot pay all its grants the appropriation is still paid whole.
#[test]
#[ignore = "thirty periods of the national game in memory: about half an hour"]
fn city_pd_is_paid_and_visits_every_period_through_thirty() {
    let mut live = adjusted_session();
    let config = live.material().city_pd().expect("City PD").config.clone();
    let county = PublicAccountId::from_bytes(config.public_account_id);
    let agency_id = OrganizationAccountId::from_bytes(config.agency_account_id);
    let agency = AccountId::Organization(agency_id);
    let mut short_periods = 0_u32;
    for _ in 0..30 {
        let identity = live.graph_session().session_identity().clone();
        let actions = babylon_practice_contract::organizer_action_batch(
            live.material().organizer_config().expect("organizer"),
            live.material().organizer_state().expect("state"),
            None,
            identity,
        )
        .expect("actions");
        let tick = live.prepare_advance(&actions).expect("prepare");
        let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
            .expect("receipts");
        live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("commit");
        let period = live.completed_tick();
        let rows: Vec<_> = receipts
            .public_budgets
            .iter()
            .filter(|row| row.public_account == county)
            .collect();
        let police = rows
            .iter()
            .find(|row| {
                row.recipient == agency
                    && row.treatment == PublicTransferTreatment::AgencyAppropriation
            })
            .expect("City PD's line");
        let (mut asked, mut granted) = (0_i128, 0_i128);
        for row in rows
            .iter()
            .filter(|row| row.treatment == PublicTransferTreatment::ProviderOperatingGrant)
        {
            asked += row.requested.micro_units();
            granted += row.paid.micro_units();
        }
        let visits: i128 = receipts
            .agency_paid
            .iter()
            .filter(|row| row.agency == agency_id)
            .map(|row| row.wage.micro_units() * i128::from(row.hours))
            .sum();
        let CircuitAccounting::Monetary(economy) = &live.material().state().accounting else {
            panic!("monetary");
        };
        let cash = economy
            .book
            .cash(AccountId::Public(county))
            .expect("county cash")
            .micro_units();
        let decision = &live
            .material()
            .city_pd()
            .expect("City PD")
            .state
            .last_decision
            .as_ref()
            .expect("a decision each period")
            .decision;
        say(&format!(
            "PERIOD {period} county_cash={cash} pd_requested={} pd_paid={} grants_requested={asked} \
             grants_paid={granted} visit_paid={visits} decision={}",
            police.requested.micro_units(),
            police.paid.micro_units(),
            match decision {
                CityPdDecision::NoCases => "NoCases",
                CityPdDecision::NoFunds { .. } => "NoFunds",
                CityPdDecision::Selected(_) => "Selected",
                CityPdDecision::Detain(_) => "Detain",
            }
        ));
        assert_eq!(police.requested.micro_units(), config.appropriation_micros);
        assert_eq!(
            police.paid, police.requested,
            "period {period}: City PD is paid in full"
        );
        assert!(
            matches!(decision, CityPdDecision::Selected(_)),
            "period {period}: City PD decides a visit"
        );
        if period > 1 {
            assert_eq!(
                visits, config.visit_cost_micros,
                "period {period}: City PD pays the visit it decided"
            );
        }
        if granted < asked {
            short_periods += 1;
        }
    }
    say(&format!(
        "SHORT periods (grants cut, City PD paid): {short_periods}"
    ));
}
