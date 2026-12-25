//! Real full-observer settlement, geographic scope and rank reconciliation.
#[path = "payment_registry.rs"]
mod payment_registry;

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::{
    AccountId, CompanyId, FinalDemandPrincipalId, PublicTransferTreatment, SiteId,
};
use babylon_persistence::company_statements::CompanyPeriodReport;
use babylon_persistence::economic_catalog::EconomicOpening;
use babylon_persistence::economic_flows::EconomicPaymentPeriod;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{
    FlowAmounts, FlowDirection, FlowGroup, FlowPage, FlowPeer, FlowQuery, FlowViewport,
    JournalError, MoneyEndpoint, MoneyLocationKind, MoneyMovement, MoneyPurpose,
    MoneyReferenceKind, PaymentSide, PeriodWindow,
};
use babylon_persistence::observer_reader::{
    ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor,
};
use babylon_persistence::qualification_audit::trade;
use babylon_tick::material_world::MaterialTickReceipts;
use postgres::{Client, Config, NoTls};
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Command;
use uuid::Uuid;

pub(super) fn query(group: FlowGroup) -> FlowQuery {
    FlowQuery {
        group,
        window: PeriodWindow { first: 1, last: 1 },
        comparison: None,
        peer: None,
        focus_group: None,
        focus: None,
        offset: 0,
        viewport_4269: None,
    }
}

pub(super) fn restricted(observer: &ObserverEconomyReader, campaign: CampaignId) {
    assert!(matches!(
        observer.household_period(campaign, 1, FinalDemandPrincipalId::from_bytes([0; 32])),
        Err(ObserverEconomyError::Authority)
    ));
    assert!(matches!(
        observer.company_decision_receipt(campaign, 1, CompanyId::from_bytes([0; 32])),
        Err(ObserverEconomyError::Authority)
    ));
    assert_eq!(
        observer.site_company_decision_for_frame(
            campaign,
            1,
            SiteId::from_bytes([0; 32]),
            [0; 32],
            [0; 32]
        ),
        Err(ObserverEconomyError::Authority)
    );
    assert_eq!(
        observer.published_company_period_statements(campaign, 1),
        Err(JournalError::Authority)
    );
    assert_eq!(
        observer.economic_payment_flows(campaign, &query(FlowGroup::Location)),
        Err(JournalError::Authority)
    );
}

fn micros(value: &str) -> i128 {
    value
        .parse()
        .expect("national audit amount fits exact i128")
}

fn reconcile(page: &FlowPage) {
    assert_eq!(
        page.groups.iter().map(|r| r.groups).sum::<u64>() + page.remainder.groups,
        page.total.groups
    );
    let lines: [fn(&FlowAmounts) -> &str; 4] = [
        |v| &v.inflow_micros,
        |v| &v.outflow_micros,
        |v| &v.internal_micros,
        |v| &v.net_micros,
    ];
    for line in lines {
        assert_eq!(
            page.groups
                .iter()
                .map(|r| micros(line(&r.current)))
                .sum::<i128>()
                + micros(line(&page.remainder.current)),
            micros(line(&page.total.current))
        );
    }
}

fn check_source_rows(
    source: &EconomicPaymentPeriod,
    sql: &mut Client,
    campaign: CampaignId,
    moves: &[MoneyMovement],
) {
    let rows=sql.query("SELECT ordinal,purpose,payer_kind,payer_id,recipient_kind,recipient_id,amount_micros::text \
      FROM public.v_observer_economic_payment_v1 WHERE campaign_id=$1 AND resolve_tick=1 ORDER BY ordinal",
      &[campaign.as_uuid()]).expect("observer settlement detail");
    assert_eq!(rows.len(), source.settlements.len());
    assert!(rows.len() < moves.len(), "reserve postings are separate");
    for (row, s) in rows.iter().zip(&source.settlements) {
        let ordinal = u64::try_from(row.get::<_, i64>("ordinal")).expect("nonnegative SQL ordinal");
        assert_eq!(ordinal, s.ordinal);
        let m = &moves[usize::try_from(ordinal).expect("source ordinal fits")];
        assert_eq!(row.get::<_, &str>("purpose"), m.purpose.as_str());
        assert_eq!(row.get::<_, &str>("amount_micros"), m.amount_micros);
        assert_eq!(row.get::<_, &str>("payer_kind"), s.payer.kind.as_str());
        assert_eq!(row.get::<_, Vec<u8>>("payer_id"), s.payer.id);
        assert_eq!(
            row.get::<_, &str>("recipient_kind"),
            s.recipient.kind.as_str()
        );
        assert_eq!(row.get::<_, Vec<u8>>("recipient_id"), s.recipient.id);
    }
}

fn wayne_viewport(
    source: &EconomicPaymentPeriod,
    sql: &mut Client,
    campaign: CampaignId,
) -> FlowViewport {
    let key = "county:26163";
    let anchor = source
        .accounts
        .iter()
        .find(|a| a.location.as_deref() == Some(key))
        .and_then(|a| a.county_internal_point.as_ref())
        .expect("captured Wayne county proxy");
    let lon: f64 = anchor.longitude.parse().expect("captured longitude");
    let lat: f64 = anchor.latitude.parse().expect("captured latitude");
    let row=sql.query_one("SELECT point_basis,public.ST_SRID(county_internal_point),\
        longitude=$2::text::numeric AND latitude=$3::text::numeric AS matches_source \
        FROM public.v_observer_economic_flow_location_v1 WHERE campaign_id=$1 AND location_key='county:26163'",
        &[campaign.as_uuid(),&anchor.longitude,&anchor.latitude]).expect("Wayne county geometry");
    assert_eq!(row.get::<_, &str>(0), "tiger_county_internal_point");
    assert_eq!(row.get::<_, i32>(1), 4269);
    assert!(row.get::<_, bool>("matches_source"));
    let missing:i64=sql.query_one("SELECT count(*) FROM public.v_observer_economic_flow_account_v1 a \
        LEFT JOIN public.v_observer_economic_flow_location_v1 l USING(campaign_id,location_key) \
        WHERE a.campaign_id=$1 AND (a.location_key IS NULL OR a.location_key NOT LIKE 'county:%') AND l.location_key IS NULL",
        &[campaign.as_uuid()]).expect("unlocated accounts counted separately").get(0);
    assert!(
        missing > 0,
        "national foreign or unlocated accounts receive no synthetic point"
    );
    FlowViewport {
        west: lon - 0.000_001,
        south: lat - 0.000_001,
        east: lon + 0.000_001,
        north: lat + 0.000_001,
    }
}

fn check_location_amounts(
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    key: &str,
    page: &FlowPage,
) {
    let accounts: BTreeMap<_, _> = source
        .accounts
        .iter()
        .map(|a| {
            (
                (a.account.kind.as_str(), a.account.id),
                a.location.as_deref(),
            )
        })
        .collect();
    let (mut i, mut o, mut t) = (0_i128, 0_i128, 0_i128);
    for s in &source.settlements {
        let payer = accounts[&(s.payer.kind.as_str(), s.payer.id)] == Some(key);
        let recipient = accounts[&(s.recipient.kind.as_str(), s.recipient.id)] == Some(key);
        let amount =
            micros(&moves[usize::try_from(s.ordinal).expect("source ordinal index")].amount_micros);
        match (payer, recipient) {
            (true, true) => t += amount,
            (true, false) => o += amount,
            (false, true) => i += amount,
            (false, false) => {}
        }
    }
    assert_eq!(
        page.total.current,
        FlowAmounts {
            inflow_micros: i.to_string(),
            outflow_micros: o.to_string(),
            internal_micros: t.to_string(),
            net_micros: (i - o).to_string()
        }
    );
    assert_eq!(
        page.total.groups, 1,
        "only the captured Wayne county proxy is inside the small viewport"
    );
    assert_eq!(page.groups[0].key.as_deref(), Some(key));
}

fn unknown_industry(source: &EconomicPaymentPeriod, moves: &[MoneyMovement], page: &FlowPage) {
    let accounts: BTreeMap<_, _> = source
        .accounts
        .iter()
        .map(|a| ((a.account.kind.as_str(), a.account.id), a.industry.as_ref()))
        .collect();
    let (mut incoming, mut outgoing, mut internal, mut ambiguous) =
        (0_i128, 0_i128, 0_i128, 0_i128);
    for payment in &source.settlements {
        let payer = (payment.payer.kind.as_str(), payment.payer.id);
        let recipient = (payment.recipient.kind.as_str(), payment.recipient.id);
        let index = usize::try_from(payment.ordinal).expect("canonical ordinal");
        let amount = micros(&moves[index].amount_micros);
        let missing_payer = accounts[&payer].is_none();
        let missing_recipient = accounts[&recipient].is_none();
        if payer == recipient && missing_payer {
            internal += amount;
            continue;
        }
        if missing_payer {
            outgoing += amount;
        }
        if missing_recipient {
            incoming += amount;
        }
        if missing_payer && missing_recipient {
            ambiguous += amount;
        }
    }
    assert!(
        ambiguous > 0,
        "actual national transfers include differently owned unclassified accounts"
    );
    let row = page
        .groups
        .iter()
        .find(|r| r.key.is_none())
        .expect("explicit unknown industry group");
    assert_eq!(
        row.current,
        FlowAmounts {
            inflow_micros: incoming.to_string(),
            outflow_micros: outgoing.to_string(),
            internal_micros: internal.to_string(),
            net_micros: (incoming - outgoing).to_string()
        }
    );
}

/// Settled money moved, excluding reservations and their refunds or cancellations.
fn gross_settled_micros(moves: &[MoneyMovement]) -> i128 {
    moves
        .iter()
        .filter(|m| {
            !matches!(
                m.purpose,
                MoneyPurpose::PurchaseReservation
                    | MoneyPurpose::PurchaseRefund
                    | MoneyPurpose::ShiftReservation
                    | MoneyPurpose::ShiftCancellation
            )
        })
        .map(|m| micros(&m.amount_micros))
        .sum()
}

/// No account of a page goes by its key alone.
fn check_described(page: &FlowPage) {
    assert!(
        page.groups.iter().all(|row| row
            .label
            .as_deref()
            .is_some_and(|label| label.contains('|') && row.key.as_deref() != Some(label))),
        "each account says where it is and what it does"
    );
}

pub(super) fn national(
    observer: &ObserverEconomyReader,
    config: &Config,
    campaign: CampaignId,
    moves: &[MoneyMovement],
) {
    let mut cursor = None;
    let source = observer
        .committed_economic_payments_with_cursor(campaign, 1, &mut cursor)
        .expect("canonical economic principals");
    let cursor = cursor.as_ref().expect("full-observer cursor");
    let mut sql = config.connect(NoTls).expect("observer SQL");
    check_company_decision(
        config,
        campaign,
        cursor,
        source.source.identity.tick_content_hash().as_bytes(),
    );
    let foundation = cursor
        .admission_handle()
        .expect("admitted economic catalog");
    let claimant = foundation
        .economic_catalog()
        .national_support_claimant()
        .expect("independent Wayne claimant in the closed campaign");
    check_household_period(
        config,
        &source,
        moves,
        foundation.view().opening,
        cursor,
        claimant.principal,
    );
    check_source_rows(&source, &mut sql, campaign, moves);
    unknown_industry(
        &source,
        moves,
        &observer
            .economic_payment_flows(campaign, &query(FlowGroup::Industry))
            .expect("unknown industry postings"),
    );
    let mut q = query(FlowGroup::Account);
    q.comparison = Some(q.window);
    let page = observer
        .economic_payment_flows(campaign, &q)
        .expect("SQL account ranking");
    assert_eq!(page.groups.len(), 20);
    assert!(page.remainder.groups > 0);
    check_described(&page);
    assert_eq!(
        page.total.net_change_micros.as_deref(),
        Some("0"),
        "same-period change"
    );
    assert_eq!(page.total.current.net_micros, "0");
    let gross = gross_settled_micros(moves);
    assert_eq!(
        gross,
        micros(&page.total.current.inflow_micros) + micros(&page.total.current.internal_micros)
    );
    reconcile(&page);
    for group in [FlowGroup::Company, FlowGroup::Counterparty] {
        let grouped = observer
            .economic_payment_flows(campaign, &query(group))
            .expect("company-aware cash endpoints");
        reconcile(&grouped);
        assert_eq!(
            gross,
            micros(&grouped.total.current.inflow_micros)
                + micros(&grouped.total.current.internal_micros)
        );
    }
    check_company_dimensions(&source, &mut sql, campaign);
    let stored = observer
        .published_company_period_statements(campaign, 1)
        .expect("durable parent and consolidated books");
    let replayed = observer
        .company_period_statements(campaign, 1)
        .expect("independent authenticated replay");
    assert_eq!(stored, replayed);
    assert_eq!(stored.companies.len(), 99);
    check_selected_company(observer, &mut sql, campaign, &stored);
    let frame = (campaign, foundation.digest());
    check_places(&source, moves, &mut sql, observer, frame);
    q.offset = 20;
    let next = observer
        .economic_payment_flows(campaign, &q)
        .expect("expanded remainder");
    assert_eq!(next.total, page.total);
    assert_eq!(next.groups[0].rank, Some(21));
    reconcile(&next);
    let mut spatial = query(FlowGroup::Location);
    spatial.viewport_4269 = Some(wayne_viewport(&source, &mut sql, campaign));
    let filtered = observer
        .economic_payment_flows(campaign, &spatial)
        .expect("qualified NAD83 viewport");
    check_location_amounts(&source, moves, "county:26163", &filtered);
    let missing = FlowQuery {
        window: PeriodWindow { first: 1, last: 2 },
        ..query(FlowGroup::Industry)
    };
    assert_eq!(
        observer.economic_payment_flows(campaign, &missing),
        Err(JournalError::CoverageAbsent)
    );
}

fn check_household_period(
    config: &Config,
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    opening: &EconomicOpening,
    cursor: &ObserverMaterialCursor,
    id: FinalDemandPrincipalId,
) {
    let durable = &source.source;
    let receipts = &durable.receipts;
    let paid = receipts
        .public_budgets
        .iter()
        .find(|row| {
            row.recipient == AccountId::Household(id)
                && row.treatment == PublicTransferTreatment::HouseholdIncomeSupport
                && row.paid.micro_units() > 0
        })
        .expect("the independent Wayne claimant received real county support");
    let age = receipts
        .household_lifecycle
        .iter()
        .find(|r| r.principal_id == id)
        .expect("funded resident age");
    let time = receipts
        .household_time
        .iter()
        .find(|r| r.principal_id == id)
        .expect("funded resident time");
    let household = trade::hex(&id.as_bytes());
    let output = Command::new(env!("CARGO_BIN_EXE_babylon-economic-projections"))
        .env_clear()
        .env(
            "BABYLON_OBSERVER_DSN",
            super::runtime_process::child_dsn(config),
        )
        .args([
            "household-period",
            "--campaign",
            &durable.campaign_id.as_uuid().to_string(),
            "--period",
            "1",
            "--household",
            &household,
        ])
        .output()
        .expect("read household through full observer CLI");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    check_household_frame(cursor, source, id, &output.stdout);
    let report: Value = serde_json::from_slice(&output.stdout).expect("household period JSON");
    assert_eq!(report["household"], household);
    assert_eq!(report["version"], 4);
    assert_eq!(report["opening_role"]["budget"], "no-earner-nonowner");
    assert_eq!(
        report["opening_role"]["authored_subject"],
        "wayne-household-support-claimants"
    );
    check_household_cash(&report["cash"], source, moves, id);
    assert_eq!(
        report["receipts_sha256"],
        trade::hex(&durable.identity.receipt_digest())
    );
    assert_eq!(
        report["world_sha256"],
        trade::hex(&durable.identity.result_world_hash())
    );
    assert_eq!(report["population"]["births"], age.births);
    assert_eq!(
        report["population"]["closing"]["age_65_plus"],
        age.closing.age_65_plus
    );
    assert_eq!(
        report["time"]["unpaid_allocated"],
        time.unpaid_allocated_hours
    );
    let budgets = report["income_support"].as_array().expect("dated support");
    assert!(budgets.iter().any(|r| r["public_payer"]
        == trade::hex(&paid.public_account.as_bytes())
        && r["paid_micros"] == paid.paid.micro_units().to_string()));
    assert_eq!(
        report["services"]
            .as_array()
            .expect("delivered services")
            .len(),
        receipts
            .household_services
            .iter()
            .filter(|r| r.principal_id == id)
            .count()
    );
    let goods = report["goods"].as_array().expect("consumed goods");
    check_household_goods(goods, opening, receipts, id);
}

fn check_household_frame(
    cursor: &ObserverMaterialCursor,
    period: &EconomicPaymentPeriod,
    principal: FinalDemandPrincipalId,
    cli: &[u8],
) {
    let source = &period.source;
    let campaign = source.campaign_id;
    let tick = source.identity.resolve_tick();
    let foundation = source.identity.foundation_digest();
    let hash = *source.identity.tick_content_hash().as_bytes();
    let read = |campaign, tick, id, foundation, hash| {
        cursor.household_period_for_frame(campaign, tick, id, foundation, hash)
    };
    let report = read(campaign, tick, principal, foundation, hash)
        .expect("exact displayed household receipt");
    let mut bytes = serde_json::to_vec(&report).expect("household report JSON");
    bytes.push(b'\n');
    assert_eq!(bytes, cli, "frame and standalone receipt bytes agree");
    let missing = FinalDemandPrincipalId::from_bytes([0; 32]);
    assert_eq!(
        read(campaign, tick, missing, foundation, hash),
        Err(ObserverEconomyError::HouseholdAbsent)
    );
    for (campaign, tick, foundation, hash) in [
        (CampaignId::from_uuid(Uuid::nil()), tick, foundation, hash),
        (campaign, 0, foundation, hash),
        (campaign, tick, [0; 32], hash),
        (campaign, tick, foundation, [0; 32]),
    ] {
        assert_eq!(
            read(campaign, tick, missing, foundation, hash),
            Err(ObserverEconomyError::SourceChanged)
        );
    }
}

fn check_household_goods(
    goods: &[Value],
    opening: &EconomicOpening,
    receipts: &MaterialTickReceipts,
    id: FinalDemandPrincipalId,
) {
    assert_ne!(goods, &[] as &[Value]);
    let household = opening
        .households
        .iter()
        .find(|h| h.principal_id == id)
        .expect("opening household");
    for demand in receipts
        .household_demand
        .iter()
        .filter(|d| d.principal_id == id)
    {
        let same = |g, u| (g, u) == (demand.good_id, demand.unit_id);
        let label = opening
            .commodity_labels
            .iter()
            .find(|g| same(g.good_id, g.unit_id))
            .expect("good and unit");
        let row = goods
            .iter()
            .find(|r| r["good"] == label.key && r["unit"] == label.unit_label)
            .expect("one reported good");
        let stock = household
            .opening_stock
            .iter()
            .find(|g| same(g.amount.good_id, g.amount.unit_id))
            .map_or(0, |g| g.amount.quantity);
        let site = opening
            .sites
            .iter()
            .find(|s| s.site_id == demand.retailer_site_id)
            .expect("captured retailer");
        let consumed = receipts
            .household_consumption
            .iter()
            .find(|r| r.principal_id == id && same(r.good_id, r.unit_id))
            .expect("consumption at close");
        assert_eq!(row["retailer_name"], site.label);
        assert_eq!(
            row["retailer_site_id"],
            trade::hex(&site.site_id.as_bytes())
        );
        assert_eq!(row["opening_stock"], stock);
        assert_eq!(row["closing_stock"], consumed.closing_quantity);
        assert_eq!(row["requested"], demand.requested_quantity);
        assert_eq!(row["admitted"], demand.admitted_quantity);
        assert_eq!(row["purchased"], demand.fulfilled_quantity);
        assert_eq!(row["expired"], demand.expired_quantity);
        assert_eq!(row["consumed"], consumed.consumed_quantity);
        assert_eq!(row["required"], consumed.required_quantity);
        assert_eq!(row["unmet"], consumed.unmet_quantity);
    }
    assert_eq!(
        goods.len(),
        receipts
            .household_consumption
            .iter()
            .filter(|r| r.principal_id == id)
            .count()
    );
}

fn check_household_cash(
    report: &Value,
    payments: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    id: FinalDemandPrincipalId,
) {
    let account = AccountId::Household(id);
    let endpoint = MoneyEndpoint::from(account);
    let accrued: i128 = payments
        .source
        .receipts
        .wage_accruals
        .iter()
        .filter(|r| r.payee == account)
        .map(|r| r.amount.micro_units())
        .sum();
    let mut paid = 0;
    let mut goods = 0;
    let mut services = 0;
    let mut site_ownership = 0;
    let mut company_ownership = 0;
    let mut public_support = 0;
    let mut mutual_aid = 0;
    let mut rental_homes = 0;
    let mut rent = 0;
    for r in &payments.settlements {
        let m = &moves[usize::try_from(r.ordinal).expect("verified journal ordinal")];
        if r.recipient == endpoint {
            let total = match (m.purpose, m.debit.kind) {
                (MoneyPurpose::WagePayment, _) => &mut paid,
                (MoneyPurpose::OwnershipDistribution, MoneyLocationKind::SiteCash) => {
                    &mut site_ownership
                }
                (MoneyPurpose::OwnershipDistribution, MoneyLocationKind::CompanyCash) => {
                    &mut company_ownership
                }
                (MoneyPurpose::PublicTransfer, _) => &mut public_support,
                (MoneyPurpose::MutualAid | MoneyPurpose::RentReturned, _) => &mut mutual_aid,
                (MoneyPurpose::RentTake, _) => &mut rental_homes,
                _ => continue,
            };
            *total += micros(&m.amount_micros);
        }
        if matches!(m.purpose, MoneyPurpose::Rent | MoneyPurpose::RentWithheld)
            && r.payer == endpoint
        {
            rent += micros(&m.amount_micros);
        }
        if m.purpose == MoneyPurpose::DeliverySettlement && r.payer == endpoint {
            if m.reference.as_ref().expect("settled order receipt").kind
                == MoneyReferenceKind::Service
            {
                services += micros(&m.amount_micros);
            } else {
                goods += micros(&m.amount_micros);
            }
        }
    }
    for (key, value) in [
        ("wages_accrued_micros", accrued),
        ("wages_paid_micros", paid),
        ("goods_purchases_settled_micros", goods),
        ("service_purchases_settled_micros", services),
        ("rent_paid_micros", rent),
    ] {
        assert_eq!(report[key], value.to_string());
    }
    for (key, value) in [
        ("site_ownership_micros", site_ownership),
        ("company_ownership_micros", company_ownership),
        ("public_support_micros", public_support),
        ("mutual_aid_micros", mutual_aid),
        ("rental_homes_micros", rental_homes),
    ] {
        assert_eq!(report["other_income_received"][key], value.to_string());
    }
}

fn check_company_decision(
    config: &Config,
    campaign: CampaignId,
    cursor: &ObserverMaterialCursor,
    content_hash: &[u8; 32],
) {
    let register = cursor.current_register().expect("authenticated register");
    let evidence = register
        .company_portfolios()
        .expect("national portfolio register")
        .companies
        .iter()
        .find(|c| !c.processes.is_empty())
        .expect("company with production evidence");
    let company = trade::hex(&evidence.company.as_bytes());
    let output = Command::new(env!("CARGO_BIN_EXE_babylon-economic-projections"))
        .env_clear()
        .env(
            "BABYLON_OBSERVER_DSN",
            super::runtime_process::child_dsn(config),
        )
        .args([
            "company-decision",
            "--campaign",
            &campaign.as_uuid().to_string(),
            "--period",
            "1",
            "--company",
            &company,
        ])
        .output()
        .expect("run full-observer decision inspection");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let decision: Value = serde_json::from_slice(&output.stdout).expect("one decision report");
    assert_eq!(decision["version"], 1);
    assert_eq!(decision["campaign"], campaign.as_uuid().to_string());
    assert_eq!(decision["tick_content_hash"], trade::hex(content_hash));
    assert_eq!(decision["company"], company);
    assert_eq!(decision["resolve_tick"], 1);
    assert_eq!(
        decision["evidence"]["operating_income_micros"][0],
        evidence.history[0].micro_units().to_string()
    );
    assert_eq!(
        decision["evidence"]["processes"]
            .as_array()
            .expect("process list")
            .len(),
        evidence.processes.len()
    );
    let alternatives = decision["alternatives"]
        .as_array()
        .expect("four alternatives");
    assert_eq!(alternatives.len(), 4);
    for (i, row) in alternatives.iter().enumerate() {
        assert_eq!(row["original_weight"], evidence.original_weights[i]);
        assert_eq!(row["eligible_weight"], evidence.weights[i]);
        assert_eq!(row["feasible"], evidence.feasible[i]);
        assert_eq!(
            row["plan"].as_array().expect("process limits").len(),
            evidence.plans[i].len()
        );
    }
    let winner = alternatives
        .iter()
        .find(|r| r["member"] == decision["selected_outcome"])
        .expect("receipt selects one enumerated branch");
    assert_eq!(winner["feasible"], true);
    assert!(winner["eligible_weight"].as_u64().expect("eligible weight") > 0);
}

fn check_selected_company(
    observer: &ObserverEconomyReader,
    sql: &mut Client,
    campaign: CampaignId,
    stored: &CompanyPeriodReport,
) {
    let first = &stored.companies[0];
    let company_bytes: Vec<u8> = sql
        .query_one("SELECT decode($1,'hex')", &[&first.company])
        .expect("actual company identity")
        .get(0);
    let company = CompanyId::from_bytes(company_bytes.try_into().expect("company identifier"));
    let books = observer
        .company_accounts_for_frame(
            campaign,
            1,
            company,
            &stored.foundation_sha256,
            &stored.tick_content_hash,
        )
        .expect("selected parent and consolidated books");
    assert_eq!(books.parent, first.parent);
    assert_eq!(books.consolidated, first.consolidated);
    assert_eq!(books.eliminations, first.eliminations);
    assert_eq!(
        observer.company_accounts_for_frame(
            campaign,
            1,
            company,
            &stored.foundation_sha256,
            &"0".repeat(64)
        ),
        Err(JournalError::SourceChanged)
    );
}

fn account_nets(source: &EconomicPaymentPeriod) -> BTreeMap<String, i128> {
    let mut nets = BTreeMap::new();
    for row in &source.settlements {
        let amount = source.source.receipts.money_transfers
            [usize::try_from(row.ordinal).expect("settlement ordinal index")]
        .credit
        .delta
        .micro_units();
        let payer = format!("{}:{}", row.payer.kind.as_str(), trade::hex(&row.payer.id));
        let recipient = format!(
            "{}:{}",
            row.recipient.kind.as_str(),
            trade::hex(&row.recipient.id)
        );
        *nets.entry(payer).or_default() -= amount;
        *nets.entry(recipient).or_default() += amount;
    }
    nets
}

/// Both closes are durable. A shop with no production process still belongs to its parent.
fn historical_site_decision(
    owner: &mut Client,
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    cursor: &ObserverMaterialCursor,
    content_hash: &[u8; 32],
) {
    let foundation = cursor
        .admission_handle()
        .expect("admitted historical foundation");
    let opening = foundation.view().opening;
    let books = observer
        .company_opening_statements(campaign)
        .expect("captured parent companies");
    let shop = books
        .companies
        .iter()
        .find(|company| company.key.function == EconomicFunction::DistributionTransport)
        .expect("private distribution company");
    let site = shop.members.first().expect("captured shop subsidiary").site;
    assert!(opening
        .sites
        .iter()
        .any(|s| s.site_id == site && s.processes.is_empty() && s.merchant.is_some()));
    let report = observer
        .site_company_decision_for_frame(campaign, 1, site, foundation.digest(), *content_hash)
        .expect("authenticate earlier period")
        .expect("whole-site parent membership");
    let stored = owner.query_one(
        "SELECT selected_outcome, draw_ticket::text, stable_carrier
         FROM babylon_state.tick_choice_receipt_v1
         WHERE campaign_id=$1 AND resolve_tick=1 AND encounter_ordinal=$2 AND rule_id='company/portfolio-investment'",
        &[campaign.as_uuid(), &i64::from(report.encounter_ordinal)],
    ).expect("the original committed draw for this company");
    assert_eq!(stored.get::<_, String>(0), report.selected_outcome);
    assert_eq!(stored.get::<_, String>(1), report.draw_ticket.to_string());
    let carrier = babylon_tick::company_graph::company_key(
        foundation.foundation_graph().scenario_scope(),
        shop.company,
    );
    assert_eq!(
        stored.get::<_, Vec<u8>>(2),
        carrier.canonical_bytes().expect("company carrier")
    );
    assert_eq!(report.campaign, campaign);
    assert_eq!(report.foundation_sha256, foundation.digest());
    assert_eq!(&report.tick_content_hash, content_hash);
    assert_eq!(report.evidence.period, 1);
    assert_eq!(report.evidence.company, shop.company);
    assert_eq!(report.company_label, shop.key.label());
    assert_eq!(
        report.evidence,
        *cursor
            .current_register()
            .expect("period one register")
            .company_portfolios()
            .expect("captured portfolios")
            .companies
            .iter()
            .find(|row| row.company == shop.company)
            .expect("shop company close")
    );

    assert_eq!(
        cursor.site_company_decision_for_frame(
            campaign,
            1,
            site,
            foundation.digest(),
            *content_hash
        ),
        Ok(Some(report.clone())),
        "the frame retains the admitted draw of a non-producing subsidiary"
    );
    assert_eq!(
        cursor.company_decision_for_frame(
            campaign,
            1,
            shop.company,
            foundation.digest(),
            *content_hash
        ),
        Ok(report),
        "the company and its shop open the same admitted draw"
    );

    let public = opening
        .sites
        .iter()
        .find(|s| s.function == EconomicFunction::PublicProvisioning)
        .expect("public provisioning site")
        .site_id;
    unowned_site_decision(
        observer,
        campaign,
        cursor,
        public,
        foundation.digest(),
        *content_hash,
    );
}

fn unowned_site_decision(
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    cursor: &ObserverMaterialCursor,
    public: SiteId,
    foundation: [u8; 32],
    content_hash: [u8; 32],
) {
    assert_eq!(
        cursor.site_company_decision_for_frame(campaign, 1, public, foundation, content_hash),
        Ok(None)
    );
    for (tick, digest, hash) in [
        (2, foundation, content_hash),
        (1, [0; 32], content_hash),
        (1, foundation, [0; 32]),
    ] {
        assert_eq!(
            cursor.site_company_decision_for_frame(campaign, tick, public, digest, hash),
            Err(ObserverEconomyError::SourceChanged)
        );
    }
    let read_public =
        |digest, hash| observer.site_company_decision_for_frame(campaign, 1, public, digest, hash);
    assert_eq!(read_public(foundation, content_hash), Ok(None));
    assert_eq!(
        read_public([0; 32], content_hash),
        Err(ObserverEconomyError::SourceChanged)
    );
    assert_eq!(
        read_public(foundation, [0; 32]),
        Err(ObserverEconomyError::SourceChanged)
    );
    assert_eq!(
        observer.site_company_decision_for_frame(campaign, 3, public, foundation, content_hash),
        Err(ObserverEconomyError::TickAbsent)
    );
    assert_eq!(
        observer.site_company_decision_for_frame(
            campaign,
            1,
            SiteId::from_bytes([0; 32]),
            foundation,
            content_hash
        ),
        Err(ObserverEconomyError::SiteAbsent)
    );
}

fn check_historical_household_frame(
    cursor: &ObserverMaterialCursor,
    prior: &EconomicPaymentPeriod,
    later: &EconomicPaymentPeriod,
) {
    let sample = prior
        .source
        .receipts
        .household_consumption
        .first()
        .expect("historical pantry");
    let read = |period: &EconomicPaymentPeriod| {
        let source = &period.source;
        cursor.household_period_for_frame(
            source.campaign_id,
            source.identity.resolve_tick(),
            sample.principal_id,
            source.identity.foundation_digest(),
            *source.identity.tick_content_hash().as_bytes(),
        )
    };
    let report = read(prior).expect("earlier displayed close while forward history stays at P2");
    assert_eq!(report.period, prior.source.identity.resolve_tick());
    assert_eq!(
        report.world_sha256,
        trade::hex(&prior.source.identity.result_world_hash())
    );
    assert_eq!(read(later), Err(ObserverEconomyError::SourceChanged));
}

pub(super) fn comparison(
    owner: &mut Client,
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
) {
    let mut cursor = None;
    let prior = observer
        .committed_economic_payments_with_cursor(campaign, 1, &mut cursor)
        .expect("first canonical payments");
    historical_site_decision(
        owner,
        observer,
        campaign,
        cursor.as_ref().expect("period one cursor"),
        prior.source.identity.tick_content_hash().as_bytes(),
    );
    let later = observer
        .committed_economic_payments_with_cursor(campaign, 2, &mut cursor)
        .expect("second canonical payments");
    let historical = observer
        .snapshot_with_cursor(campaign, 1, &mut cursor)
        .expect("ordinary historical observer frame");
    let cursor = cursor
        .as_ref()
        .expect("authenticated frame and forward history");
    assert_eq!(
        cursor.completed_tick(),
        2,
        "opening an earlier frame preserves the reusable forward history"
    );
    let company = cursor
        .current_register()
        .expect("P2")
        .company_portfolios()
        .expect("national policy")
        .companies[0]
        .company;
    let report = cursor
        .company_decision_for_frame(
            campaign,
            1,
            company,
            prior.source.identity.foundation_digest(),
            *prior.source.identity.tick_content_hash().as_bytes(),
        )
        .expect("P1 draw, independent of the retained P2 history");
    assert_eq!(report.evidence.period, historical.resolve_tick);
    assert_eq!(
        cursor.company_decision_for_frame(
            campaign,
            2,
            company,
            later.source.identity.foundation_digest(),
            *later.source.identity.tick_content_hash().as_bytes()
        ),
        Err(ObserverEconomyError::SourceChanged)
    );
    check_historical_household_frame(cursor, &prior, &later);
    let before = account_nets(&prior);
    let after = account_nets(&later);
    let (key, current) = after
        .iter()
        .find(|(key, value)| before.get(*key).copied().unwrap_or(0) != **value)
        .expect("two national periods have a changing account net");
    let previous = before.get(key).copied().unwrap_or(0);
    let q = FlowQuery {
        window: PeriodWindow { first: 2, last: 2 },
        comparison: Some(PeriodWindow { first: 1, last: 1 }),
        focus: Some(key.clone()),
        ..query(FlowGroup::Account)
    };
    let report = observer
        .economic_payment_flows(campaign, &q)
        .expect("focused counterparties for unequal periods");
    // A payer's outflow is the recipient's inflow; report totals sum the counterparty perspectives.
    assert_eq!(micros(&report.total.current.net_micros), -current);
    assert_eq!(
        micros(
            &report
                .total
                .comparison
                .as_ref()
                .expect("requested comparison")
                .net_micros
        ),
        -previous
    );
    assert_eq!(
        micros(
            report
                .total
                .net_change_micros
                .as_deref()
                .expect("change from prior period")
        ),
        previous - current
    );
    reconcile(&report);
}

fn check_company_dimensions(
    source: &EconomicPaymentPeriod,
    sql: &mut Client,
    campaign: CampaignId,
) {
    let mut expected = BTreeMap::new();
    for account in &source.accounts {
        let company = account
            .company
            .map(|key| (key.id().as_bytes().to_vec(), key.label()));
        expected.insert(
            (
                account.account.kind.as_str().to_owned(),
                account.account.id.to_vec(),
            ),
            company,
        );
    }
    for row in sql.query("SELECT account_kind,account_id,company_id,company_label FROM public.v_observer_economic_flow_account_v2 WHERE campaign_id=$1",&[campaign.as_uuid()]).expect("authenticated account dimensions"){
        let key=(row.get::<_,String>(0),row.get::<_,Vec<u8>>(1));
        let group=row.get::<_,Option<Vec<u8>>>(2).zip(row.get::<_,Option<String>>(3));
        if key.0=="household_cash"||key.0=="public_cash"||key.0=="organization_cash"{assert!(group.is_none());}
        assert_eq!(expected.remove(&key),Some(group));
    }
    assert!(expected.is_empty());
    let checks=sql.query_one("WITH c AS (SELECT * FROM public.v_observer_economic_company_v1 WHERE campaign_id=$1),
        m AS (SELECT company_id,count(*) AS sites,sum(opening_employed) AS employed,sum(swept_micros) AS swept,
            sum(original_capital_micros) AS capital FROM public.v_observer_economic_company_member_v1 WHERE campaign_id=$1 GROUP BY company_id),
        claims AS (SELECT * FROM public.v_observer_economic_company_claim_v1 WHERE campaign_id=$1),
        sources AS (SELECT s.company_id,s.beneficiary_kind,s.beneficiary_id,
            sum(s.capital_micros*s.original_shares*div(c.common_denominator,s.site_total_shares)) AS weight
            FROM public.v_observer_economic_company_claim_source_v1 s JOIN c USING(company_id)
            WHERE s.campaign_id=$1 GROUP BY s.company_id,s.beneficiary_kind,s.beneficiary_id)
        SELECT (SELECT count(*) FROM c),
            NOT EXISTS(SELECT FROM c LEFT JOIN m USING(company_id)
            WHERE (c.sites,c.employed,c.opening_cash_micros,c.original_capital_micros)
                IS DISTINCT FROM (m.sites,m.employed,m.swept,m.capital)),
            NOT EXISTS(SELECT FROM sources s FULL JOIN claims b USING(company_id,beneficiary_kind,beneficiary_id)
            WHERE s.weight IS DISTINCT FROM b.weight),
            NOT EXISTS(SELECT FROM c WHERE c.total_weight IS DISTINCT FROM
                (SELECT sum(claims.weight) FROM claims WHERE claims.company_id=c.company_id))",
        &[campaign.as_uuid()]).expect("source claims recombine with exact integer arithmetic");
    assert_eq!(checks.get::<_, i64>(0), 99);
    assert!(checks.get::<_, bool>(1) && checks.get::<_, bool>(2) && checks.get::<_, bool>(3));
}

fn directional_micros(amounts: &FlowAmounts) -> [i128; 3] {
    [
        micros(&amounts.inflow_micros),
        micros(&amounts.outflow_micros),
        micros(&amounts.internal_micros),
    ]
}

/// What Wayne paid and was paid, with its uses, comes to what the settlements themselves say, end by end.
fn check_place_payments(
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    foundation: [u8; 32],
) {
    let hash = *source.source.identity.tick_content_hash().as_bytes();
    let [foundation, hash] = [foundation, hash].map(super::identity_hex);
    let home = "county:26163";
    let stands: BTreeMap<_, _> = source
        .accounts
        .iter()
        .map(|a| ((a.account.kind.as_str(), a.account.id), &a.location))
        .collect();
    let mut expected = BTreeMap::<(PaymentSide, Option<String>, String), u128>::new();
    for s in &source.settlements {
        let from = stands[&(s.payer.kind.as_str(), s.payer.id)];
        let to = stands[&(s.recipient.kind.as_str(), s.recipient.id)];
        let (side, end) = match (from.as_deref() == Some(home), to.as_deref() == Some(home)) {
            (true, true) => (PaymentSide::Inside, None),
            (true, false) => (PaymentSide::Out, to.clone()),
            (false, true) => (PaymentSide::In, from.clone()),
            (false, false) => continue,
        };
        let payment = &moves[usize::try_from(s.ordinal).expect("ordinal")];
        let amount = u128::try_from(micros(&payment.amount_micros)).expect("a payment is positive");
        *expected
            .entry((side, end, format!("{:?}", payment.purpose)))
            .or_default() += amount;
    }
    let place = home.parse().expect("Wayne's key");
    let read = observer
        .place_payments_for_frame(campaign, 1, place, &foundation, &hash)
        .expect("Wayne's payments");
    let mut found = BTreeMap::new();
    for row in &read {
        let end = row.end.map(|end| end.to_string());
        *found
            .entry((row.side, end, format!("{:?}", row.purpose)))
            .or_default() += row.amount_micros;
        assert_eq!(
            row.trade.is_some(),
            row.reference == Some(MoneyReferenceKind::Service),
            "a service names its trade and nothing else does: {row:?}"
        );
    }
    assert_eq!(found, expected);
    assert_eq!(
        observer.place_payments_for_frame(campaign, 1, place, &foundation, &"0".repeat(64)),
        Err(JournalError::SourceChanged)
    );
}

/// The payments of one county, of one place and of the whole country.
fn check_places(
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    sql: &mut Client,
    observer: &ObserverEconomyReader,
    (campaign, foundation): (CampaignId, [u8; 32]),
) {
    check_county_counterparties(source, moves, observer, campaign);
    check_place_payments(source, moves, observer, campaign, foundation);
    check_country_money(source, moves, sql, observer, campaign, foundation);
}

/// What moved between every two places comes to what the settlements themselves say, and the books of each place
/// to the closing statements of its businesses.
fn check_country_money(
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    sql: &mut Client,
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
    foundation: [u8; 32],
) {
    let hash = *source.source.identity.tick_content_hash().as_bytes();
    let [foundation, hash] = [foundation, hash].map(super::identity_hex);
    let stands: BTreeMap<_, _> = source
        .accounts
        .iter()
        .map(|a| ((a.account.kind.as_str(), a.account.id), &a.location))
        .collect();
    let mut expected = BTreeMap::<(Option<String>, Option<String>, String), u128>::new();
    for s in &source.settlements {
        let from = stands[&(s.payer.kind.as_str(), s.payer.id)];
        let to = stands[&(s.recipient.kind.as_str(), s.recipient.id)];
        let payment = &moves[usize::try_from(s.ordinal).expect("ordinal")];
        let amount = u128::try_from(micros(&payment.amount_micros)).expect("a payment is positive");
        *expected
            .entry((from.clone(), to.clone(), format!("{:?}", payment.purpose)))
            .or_default() += amount;
    }
    let read = observer
        .country_money_for_frame(campaign, 1, &foundation, &hash)
        .expect("the country's money");
    let mut found = BTreeMap::new();
    for row in &read.flows {
        let [from, to] = [row.from, row.to].map(|end| end.map(|end| end.to_string()));
        *found
            .entry((from, to, format!("{:?}", row.purpose)))
            .or_default() += row.amount_micros;
    }
    assert_eq!(found, expected);
    let all: String = sql
        .query_one(
            "SELECT sum(closing_cash_micros+closing_purchase_reserves_micros+closing_payroll_reserves_micros\
             +closing_inventory_micros)::text FROM public.v_observer_site_statement_v1 \
             WHERE campaign_id=$1 AND resolve_tick=1",
            &[campaign.as_uuid()],
        )
        .expect("the closing statements")
        .get(0);
    let held: u128 = read
        .books
        .iter()
        .map(|place| place.cash.closing + place.stock.closing)
        .sum();
    assert_eq!(held.to_string(), all);
    assert!(read
        .books
        .windows(2)
        .all(|pair| pair[0].place != pair[1].place));
    assert_eq!(
        observer.country_money_for_frame(campaign, 1, &foundation, &"0".repeat(64)),
        Err(JournalError::SourceChanged)
    );
}

fn check_county_counterparties(
    source: &EconomicPaymentPeriod,
    moves: &[MoneyMovement],
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
) {
    let accounts: BTreeMap<_, _> = source
        .accounts
        .iter()
        .map(|a| ((a.account.kind.as_str(), a.account.id), a))
        .collect();
    let mut expected = BTreeMap::<String, [i128; 3]>::new();
    let mut places = BTreeMap::new();
    let home = Some("county:26163");
    for s in &source.settlements {
        let payer = accounts[&(s.payer.kind.as_str(), s.payer.id)];
        let recipient = accounts[&(s.recipient.kind.as_str(), s.recipient.id)];
        let (peer, dir) = match (
            payer.location.as_deref() == home,
            recipient.location.as_deref() == home,
        ) {
            (true, true) => (payer, 2),
            (true, false) => (recipient, 0),
            (false, true) => (payer, 1),
            (false, false) => continue,
        };
        let key = peer.company.map_or_else(
            || {
                format!(
                    "{}:{}",
                    peer.account.kind.as_str(),
                    trade::hex(&peer.account.id)
                )
            },
            |c| format!("company:{}", trade::hex(&c.identity())),
        );
        let n = micros(&moves[usize::try_from(s.ordinal).expect("ordinal")].amount_micros);
        *places
            .entry((key.clone(), dir, peer.location.clone()))
            .or_insert(0_i128) += n;
        expected.entry(key).or_default()[dir] += n;
    }
    let scoped = FlowQuery {
        focus: home.map(str::to_owned),
        focus_group: Some(FlowGroup::Location),
        ..query(FlowGroup::Counterparty)
    };
    let page = observer
        .economic_payment_flows(campaign, &scoped)
        .expect("rank counterparties of Wayne");
    let total = expected
        .values()
        .fold([0; 3], |[i, o, t], v| [i + v[0], o + v[1], t + v[2]]);
    assert_eq!(directional_micros(&page.total.current), total);
    assert!(total[2] > 0);
    assert!(expected.keys().any(|k| k.starts_with("company:")));
    assert!(expected.keys().any(|k| k.starts_with("household_cash:")));
    assert_eq!(page.total.groups, expected.len() as u64);
    for row in &page.groups {
        assert_eq!(
            directional_micros(&row.current),
            expected[row.key.as_ref().expect("actual peer")]
        );
    }
    let selected = page
        .groups
        .iter()
        .find(|r| r.key.as_deref().is_some_and(|k| k.starts_with("company:")))
        .expect("company counterparty");
    for (index, direction) in [
        FlowDirection::Inbound,
        FlowDirection::Outbound,
        FlowDirection::Within,
    ]
    .into_iter()
    .enumerate()
    {
        let constrained = FlowQuery {
            group: FlowGroup::Location,
            peer: Some(FlowPeer {
                group: FlowGroup::Counterparty,
                key: selected.key.clone(),
                direction,
            }),
            ..scoped.clone()
        };
        let legs = observer
            .economic_payment_flows(campaign, &constrained)
            .expect("actual geographic legs");
        let exact = directional_micros(&selected.current)[index];
        let mut wanted = [0; 3];
        wanted[index] = exact;
        assert_eq!(directional_micros(&legs.total.current), wanted);
        let key = selected.key.as_ref().expect("captured company");
        for location in &legs.groups {
            wanted[index] = places[&(key.clone(), index, location.key.clone())];
            assert_eq!(directional_micros(&location.current), wanted);
        }
    }
    reconcile(&page);
}

use babylon_persistence::money_journal::MoneyJournalWriter;

// A positive mutation of one original carrying amount leaves the number of claims,
// every beneficial weight and the parent's capital intact. Retry still rechecks it.
fn alter_original_holding(owner: &mut Client, campaign: CampaignId) -> (i32, String, Vec<u8>) {
    let sql = "UPDATE babylon_state.economic_company_original_share_v1 h
        SET original_carrying_micros = h.original_carrying_micros+1
        WHERE (campaign_id,site_key,beneficiary_kind,beneficiary_id) = (
            SELECT campaign_id,site_key,beneficiary_kind,beneficiary_id
            FROM babylon_state.economic_company_original_share_v1
            WHERE campaign_id=$1 AND original_carrying_micros=0
            ORDER BY site_key,beneficiary_kind,beneficiary_id LIMIT 1)
        RETURNING site_key,beneficiary_kind,beneficiary_id";
    let row = owner
        .query_one(sql, &[campaign.as_uuid()])
        .expect("one historical zero-cost holding");
    (row.get(0), row.get(1), row.get(2))
}

/// The publication that stores a campaign's opening counts its rows in the same transaction, so a second campaign in a
/// database is planned as the first is. `last_analyze` leaves out what autovacuum does, which comes too late: it can't
/// see the rows before the publication commits.
pub(super) fn opening_rows_are_counted(owner: &mut Client, campaign: CampaignId) {
    for table in [
        "site_principal_v1",
        "economic_company_v1",
        "economic_company_member_key_v1",
        "economic_company_original_share_v1",
    ] {
        let row = owner
            .query_one(
                "SELECT t.last_analyze IS NOT NULL,
                        $2::text = ANY(s.most_common_vals::text::text[])
                 FROM pg_catalog.pg_stat_user_tables t
                 JOIN pg_catalog.pg_stats s ON (s.schemaname,s.tablename)=(t.schemaname,t.relname)
                 WHERE t.schemaname='babylon_state' AND t.relname=$1::text::name AND s.attname='campaign_id'",
                &[&table, &campaign.as_uuid().to_string()],
            )
            .expect("the table's statistics");
        assert_eq!(
            (row.get::<_, bool>(0), row.get::<_, Option<bool>>(1)),
            (true, Some(true)),
            "the publication counts the rows of {table}, and this campaign's are among them"
        );
    }
}

pub(super) fn check_company_rebuild(
    owner: &mut Client,
    observer: &ObserverEconomyReader,
    writer: &MoneyJournalWriter,
    campaign: CampaignId,
) {
    let expected = observer
        .published_company_period_statements(campaign, 2)
        .expect("prior committed company statements");
    let (site_key, owner_kind, owner_id) = alter_original_holding(owner, campaign);
    assert_eq!(
        writer.publish(observer, campaign, 2),
        Err(JournalError::Projection),
        "unchanged rank and row counts must not hide an altered original holding"
    );
    let registry = payment_registry::seed(owner, campaign);
    let original:Vec<u8>=owner.query_one("SELECT checkpoint_bytes FROM babylon_state.company_accounting_checkpoint_v1 WHERE campaign_id=$1 AND resolve_tick=1",&[campaign.as_uuid()]).expect("prior basis seed").get(0);
    owner.execute("UPDATE babylon_state.company_accounting_checkpoint_v1 SET checkpoint_bytes=checkpoint_bytes||decode('ff','hex') WHERE campaign_id=$1 AND resolve_tick=1",&[campaign.as_uuid()]).expect("damage only the disposable derived seed");
    let company:Vec<u8>=owner.query_one("SELECT company_id FROM babylon_state.company_elimination_v1 WHERE campaign_id=$1 AND resolve_tick=2 ORDER BY company_id LIMIT 1",&[campaign.as_uuid()]).expect("one group").get(0);
    let id = CompanyId::from_bytes(company.as_slice().try_into().expect("captured company id"));
    let selected = || {
        observer.company_accounts_for_frame(
            campaign,
            2,
            id,
            &expected.foundation_sha256,
            &expected.tick_content_hash,
        )
    };
    let original_selected = selected().expect("verified selected company before corruption");
    assert_eq!(owner.execute(
        "UPDATE babylon_state.company_statement_income_v1 SET sales_micros=sales_micros+1,cost_of_goods_sold_micros=cost_of_goods_sold_micros+1
          WHERE campaign_id=$1 AND resolve_tick=2 AND company_id=$2 AND scope='parent'",
        &[campaign.as_uuid(), &company],
    ).expect("balanced income-line corruption in disposable projection"),1);
    assert_eq!(selected(), Err(JournalError::Projection));
    assert_eq!(owner.execute("UPDATE babylon_state.company_statement_balance_v1 SET cash_micros=cash_micros+1,assets_micros=assets_micros+1,equity_micros=equity_micros+1
        WHERE campaign_id=$1 AND resolve_tick=2 AND company_id=$2 AND scope='consolidated' AND boundary='closing'",&[campaign.as_uuid(),&company]).expect("tamper one disposable derived balance"),1);
    assert_eq!(
        observer.published_company_period_statements(campaign, 2),
        Err(JournalError::Projection)
    );
    writer
        .rebuild(observer, campaign, 2)
        .expect("replay past the rejected prior seed and replace derived rows");
    assert_eq!(
        observer
            .published_company_period_statements(campaign, 2)
            .expect("reread repaired facts"),
        expected
    );
    assert_eq!(
        selected().expect("repaired selected company"),
        original_selected
    );
    registry.check_repair(owner, campaign);
    let repaired = owner.query_one(
        "SELECT original_carrying_micros=0 FROM babylon_state.economic_company_original_share_v1
         WHERE (campaign_id,site_key,beneficiary_kind,beneficiary_id)=($1,$2,$3,$4)",
        &[campaign.as_uuid(), &site_key, &owner_kind, &owner_id],
    ).expect("reconstructed historical holding");
    assert!(repaired.get::<_, bool>(0));
    owner.execute("UPDATE babylon_state.company_accounting_checkpoint_v1 SET checkpoint_bytes=$2 WHERE campaign_id=$1 AND resolve_tick=1",&[campaign.as_uuid(),&original]).expect("restore the original fixture seed");
}
