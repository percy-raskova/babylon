//! Physical movement references must reject invalid writes and retire with their blocks.
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::MoneyPurpose;
use postgres::error::SqlState;
use postgres::types::ToSql;
use postgres::Client;

const LABOR: &str = "babylon_state.labor_movement_block_v1";
const MONEY: &str = "babylon_state.money_movement_block_v1";

fn refuse(owner: &mut Client, statement: &str, params: &[&(dyn ToSql + Sync)], code: &SqlState) {
    match owner.execute(statement, params) {
        Ok(changed) => panic!("expected {code:?} from {statement}, changed {changed} rows"),
        Err(error) => assert_eq!(error.code(), Some(code), "{statement}: {error}"),
    }
}

pub(super) fn retained_labor(owner: &mut Client, campaign: CampaignId) {
    let id = campaign.as_uuid();
    let selected = owner.query_one(
        &format!("SELECT block_ordinal, source_node[1]/256 AS parent FROM {LABOR}
          WHERE campaign_id=$1 AND resolve_tick=2 AND cardinality(slots)>=2 ORDER BY block_ordinal LIMIT 1"),
        &[id],
    ).expect("retained Michigan labor movements with at least two slots");
    let block: i64 = selected.get("block_ordinal");
    let parent: i64 = selected.get("parent");
    let scope = "WHERE campaign_id=$1 AND resolve_tick=2 AND block_ordinal=$2";
    for change in [
        "source_node[1]=(SELECT max(last_ordinal)+1 FROM babylon_state.labor_node_block_v1 WHERE campaign_id=$1 AND resolve_tick=2)",
        "resolve_tick=9223372036854775807",
    ] {
        refuse(owner, &format!("UPDATE {LABOR} SET {change} {scope}"), &[id, &block], &SqlState::FOREIGN_KEY_VIOLATION);
    }
    for table in ["labor_movement_roster_v1", "labor_node_block_v1"] {
        refuse(
            owner,
            &format!("DELETE FROM babylon_state.{table} {scope}"),
            &[id, &parent],
            &SqlState::FOREIGN_KEY_VIOLATION,
        );
    }
    for change in ["slots[2]=slots[1]", "unknown_opening[1]=NULL"] {
        refuse(
            owner,
            &format!("UPDATE {LABOR} SET {change} {scope}"),
            &[id, &block],
            &SqlState::CHECK_VIOLATION,
        );
    }
}

pub(super) fn retained_money(owner: &mut Client, campaign: CampaignId) {
    let id = campaign.as_uuid();
    let selected = owner
        .query_one(
            &format!(
                "SELECT block_ordinal, p.i, payer_key[p.i] AS payer FROM {MONEY}
            CROSS JOIN LATERAL generate_subscripts(payer_key,1) p(i)
            WHERE campaign_id=$1 AND resolve_tick=1 AND payer_key[p.i] IS NOT NULL
            ORDER BY block_ordinal,p.i LIMIT 1"
            ),
            &[id],
        )
        .expect("retained national transfer with a recorded payer");
    let block: i64 = selected.get("block_ordinal");
    let index: i32 = selected.get("i");
    let payer: i32 = selected.get("payer");
    let scope = "WHERE campaign_id=$1 AND resolve_tick=1 AND block_ordinal=$2";
    refuse(
        owner,
        &format!("UPDATE {MONEY} SET payer_key[$3]=-1 {scope}"),
        &[id, &block, &index],
        &SqlState::FOREIGN_KEY_VIOLATION,
    );
    refuse(owner, "DELETE FROM babylon_state.money_movement_account_v1 WHERE campaign_id=$1 AND resolve_tick=1 AND account_key=$2", &[id, &payer], &SqlState::FOREIGN_KEY_VIOLATION);
    for change in [
        "reference_id=ARRAY[]::bytea[]",
        "amount_micros[1]=170141183460469231731687303715884105728",
    ] {
        refuse(
            owner,
            &format!("UPDATE {MONEY} SET {change} {scope}"),
            &[id, &block],
            &SqlState::CHECK_VIOLATION,
        );
    }
}

pub(super) fn retired(owner: &mut Client, campaign: CampaignId) {
    for table in [
        "labor_movement_roster_v1",
        "money_movement_account_v1",
        "labor_movement_block_v1",
        "money_movement_block_v1",
    ] {
        let exists: bool = owner.query_one(
            &format!("SELECT EXISTS(SELECT FROM babylon_state.{table} WHERE campaign_id=$1 AND resolve_tick=1)"),
            &[campaign.as_uuid()],
        ).expect("inspect expired movement storage").get(0);
        assert!(!exists, "expired {table} still holds a period-one row");
    }
}

/// The cash purpose after this one. The match is exhaustive, so a purpose added to the journal is a
/// compile error here until the installed checks are tried with it. The six purposes of a
/// purchase or a shift carry a reference and are not cash purposes.
fn next_cash_purpose(purpose: MoneyPurpose) -> Option<MoneyPurpose> {
    use MoneyPurpose as P;
    Some(match purpose {
        P::PurchaseReservation
        | P::DeliverySettlement
        | P::PurchaseRefund
        | P::ShiftReservation
        | P::WagePayment
        | P::ShiftCancellation => P::Tax,
        P::Tax => P::PublicTransfer,
        P::PublicTransfer => P::HouseholdTransfer,
        P::HouseholdTransfer => P::OwnershipDistribution,
        P::OwnershipDistribution => P::CapitalContribution,
        P::CapitalContribution => P::TransportService,
        P::TransportService => P::MutualAid,
        P::MutualAid => P::TradeCredit,
        P::TradeCredit => P::TradeCreditPayment,
        P::TradeCreditPayment => P::OrganizationPayment,
        P::OrganizationPayment => P::PublicDebtSale,
        P::PublicDebtSale => P::PublicDebtInterest,
        P::PublicDebtInterest => P::PublicDebtRepayment,
        P::PublicDebtRepayment => P::Rent,
        P::Rent => P::RentWithheld,
        P::RentWithheld => P::RentReleased,
        P::RentReleased => P::RentReturned,
        P::RentReturned => P::MortgagePayment,
        P::MortgagePayment => P::RentTake,
        P::RentTake => P::StreetSale,
        P::StreetSale => P::Theft,
        P::Theft => P::HomeLoanInterest,
        P::HomeLoanInterest => P::HomeLoanPrincipal,
        P::HomeLoanPrincipal => P::HomePurchase,
        P::HomePurchase => return None,
    })
}

const BLOCK: &str = "INSERT INTO babylon_state.money_movement_block_v1
    (campaign_id,resolve_tick,block_ordinal,slots,purpose,reference_kind,reference_id,payer_key,recipient_key,amount_micros)
    VALUES ($1,1,$2,ARRAY[0]::smallint[],ARRAY[$3::text],ARRAY[NULL]::text[],ARRAY[NULL]::bytea[],
        ARRAY[2147483646],ARRAY[2147483647],ARRAY[5]::numeric[])";
const TOTAL: &str = "INSERT INTO babylon_state.money_movement_total_v1
    (campaign_id,resolve_tick,purpose,movement_count,amount_micros) VALUES ($1,1,$2,1,5)";

/// Write one cash movement and one period total of each cash purpose to the installed tables, in
/// a transaction that is rolled back. The period is a deferred reference, so only the values'
/// checks decide. Returns the names PostgreSQL refused, each with the table that refused it.
pub(super) fn refused_cash_purposes(owner: &mut Client, campaign: CampaignId) -> Vec<String> {
    let id = campaign.as_uuid();
    let mut tx = owner.transaction().expect("open the trial transaction");
    tx.execute(
        "INSERT INTO babylon_state.economic_flow_account_v1
            (campaign_id,account_key,foundation_sha256,account_kind,account_id)
         SELECT f.campaign_id,k,f.foundation_sha256,kind,decode(repeat(id,32),'hex')
         FROM babylon_state.material_campaign_foundation_v3 f,
            (VALUES (2147483646,'site_cash','f1'),(2147483647,'public_cash','f2')) v(k,kind,id)
         WHERE f.campaign_id=$1",
        &[id],
    )
    .map(|rows| assert_eq!(rows, 2, "the campaign admits two trial accounts"))
    .expect("the trial accounts are stored");
    let mut refused = Vec::new();
    let names = std::iter::successors(Some(MoneyPurpose::Tax), |p| next_cash_purpose(*p))
        .map(MoneyPurpose::as_str)
        .chain(["no_such_purpose"]);
    for (ordinal, name) in names.enumerate() {
        let ordinal = i64::try_from(ordinal).expect("small fixture");
        let trials: [(&str, &str, &[&(dyn ToSql + Sync)]); 2] = [
            ("money_movement_block_v1", BLOCK, &[id, &ordinal, &name]),
            ("money_movement_total_v1", TOTAL, &[id, &name]),
        ];
        for (table, statement, params) in trials {
            let mut trial = tx.transaction().expect("open the savepoint");
            match trial.execute(statement, params) {
                Ok(rows) => {
                    assert_eq!(rows, 1, "{table} stores one {name} row");
                    trial.commit().expect("keep the admitted row");
                }
                Err(error) => {
                    assert_eq!(
                        error.code(),
                        Some(&SqlState::CHECK_VIOLATION),
                        "{table} refuses {name} only by its check: {error}"
                    );
                    refused.push(format!("{name} by {table}"));
                }
            }
        }
    }
    tx.rollback().expect("discard the trial rows");
    refused
}
