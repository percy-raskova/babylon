//! Atomic owner publication and full-observer SQL access.
use super::handover::StoredCarry;
use super::payment_storage::Admission;
use super::statement_storage::SiteBinding;
use super::{
    labor_source, labor_storage, model, payment_storage, statement_storage, JournalError,
    JournalFounding, MoneyEndpoint, MoneyLocationKind, MoneyMovement, MoneyPurpose, MoneyReference,
    MoneyReferenceKind, MoneyTotal, PeriodRecords, PublishReport, RecordedPeriod,
};
use crate::identity::CampaignId;
use crate::observer_reader::{
    ObserverEconomyReader, ObserverMaterialCursor, ObserverVisibility, ReceiptPurpose,
};
use crate::production_projection::diagnostics::{Stage, Timing};
use babylon_material_circuit::SiteId;
use babylon_tick::material_replay::IdentifiedMaterialTick;
use postgres::{Client, Config, Error, GenericClient, IsolationLevel, NoTls, Row, Transaction};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

const JOURNAL_LOCK_KEY: i64 = 0xbab1_4d01;

/// Separate publication authority; constructor admission alone never grants a write.
pub struct MoneyJournalWriter {
    config: Config,
}

pub(crate) const VIEWS: [&str; 28] = [
    "public.v_observer_money_journal_period_v1",
    "public.v_observer_money_movement_v1",
    "public.v_observer_money_movement_total_v1",
    "public.v_observer_economic_flow_location_v1",
    "public.v_observer_economic_flow_account_v1",
    "public.v_observer_economic_company_v1",
    "public.v_observer_economic_company_member_v1",
    "public.v_observer_economic_company_claim_v1",
    "public.v_observer_economic_company_claim_source_v1",
    "public.v_observer_economic_flow_account_v2",
    "public.v_observer_economic_payment_v1",
    "public.v_observer_site_statement_v1",
    "public.v_observer_site_stock_balance_v1",
    "public.v_observer_company_accounting_period_v1",
    "public.v_observer_company_accounting_checkpoint_v1",
    "public.v_observer_company_statement_balance_v1",
    "public.v_observer_company_statement_income_v1",
    "public.v_observer_company_statement_cash_flow_v1",
    "public.v_observer_company_elimination_v1",
    "public.v_observer_company_realization_entry_v1",
    "public.v_observer_labor_period_v1",
    "public.v_observer_labor_checkpoint_v1",
    "public.v_observer_labor_node_v1",
    "public.v_observer_labor_movement_v1",
    "public.v_observer_labor_position_v1",
    "public.v_share_market_period_v1",
    "public.v_share_line_v1",
    "public.v_observer_share_place_v1",
];
const COLUMNS: &str = "ordinal, purpose, reference_kind, reference_id, debit_kind, debit_id, credit_kind, credit_id, amount_micros::text";
const KEEP_PERIODS: i64 = 13;

/// Remove expired labor and custody detail from an owner transaction, keeping
/// permanent coverage, statement history, every thirteenth checkpoint and the newest stored one.
/// Publication derives the inclusive cutoff from the last committed period.
/// # Errors
/// Returns a database error if any scoped deletion or coverage update fails.
pub fn prune_money_journal_detail(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    cutoff: i64,
) -> Result<(), JournalError> {
    if cutoff <= 0 {
        return Ok(());
    }
    remove_detail(tx, campaign, 1..=cutoff)?;
    // The newest stored period keeps its checkpoints however old it is: the next one goes on from them.
    for (table, coverage) in [
        (
            "company_accounting_checkpoint_v1",
            "company_accounting_period_v1",
        ),
        ("labor_checkpoint_v1", "labor_period_v1"),
    ] {
        let sql = format!(
            "DELETE FROM babylon_state.{table}
             WHERE campaign_id=$1 AND resolve_tick <= $2 AND resolve_tick % 13 <> 0
               AND resolve_tick < (SELECT max(resolve_tick) FROM babylon_state.{coverage} WHERE campaign_id=$1)"
        );
        tx.execute(&sql, &[campaign.as_uuid(), &cutoff])
            .map_err(|_| JournalError::Database)?;
    }
    tx.execute(
        "UPDATE babylon_state.money_journal_period_v1 SET detail_retained=false
         WHERE campaign_id=$1 AND resolve_tick <= $2 AND detail_retained",
        &[campaign.as_uuid(), &cutoff],
    )
    .map_err(|_| JournalError::Database)?;
    Ok(())
}

fn digest(rows: &[MoneyMovement]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"babylon.money-movements.v1\0");
    for row in rows {
        hash.update(row.ordinal.to_be_bytes());
        hash.update(row.purpose.as_str().as_bytes());
        hash.update([0]);
        if let Some(reference) = &row.reference {
            hash.update(reference.kind.as_str().as_bytes());
            hash.update([0]);
            hash.update(reference.id);
        } else {
            hash.update([0]);
        }
        for endpoint in [&row.debit, &row.credit] {
            hash.update(endpoint.kind.as_str().as_bytes());
            hash.update([0]);
            hash.update(endpoint.id);
        }
        hash.update(row.amount_micros.as_bytes());
        hash.update([0]);
    }
    hash.finalize().into()
}
fn bytes(row: &Row, key: &str) -> Result<[u8; 32], JournalError> {
    let bytes: Vec<u8> = row.try_get(key).map_err(|_| JournalError::Projection)?;
    bytes.try_into().map_err(|_| JournalError::Projection)
}
fn rows(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: i64,
) -> Result<Vec<MoneyMovement>, JournalError> {
    let sql = format!("SELECT {COLUMNS} FROM public.v_observer_money_movement_v1 WHERE campaign_id=$1 AND resolve_tick=$2 ORDER BY ordinal");
    let mut result = Vec::new();
    for row in client
        .query(&sql, &[campaign.as_uuid(), &tick])
        .map_err(|_| JournalError::Database)?
    {
        let reference_kind: Option<String> = row
            .try_get("reference_kind")
            .map_err(|_| JournalError::Projection)?;
        let reference = match reference_kind {
            Some(kind) => Some(MoneyReference {
                kind: MoneyReferenceKind::parse(&kind)?,
                id: bytes(&row, "reference_id")?,
            }),
            None => None,
        };
        let ordinal: i64 = row
            .try_get("ordinal")
            .map_err(|_| JournalError::Projection)?;
        let amount: String = row
            .try_get("amount_micros")
            .map_err(|_| JournalError::Projection)?;
        if amount
            .parse::<i128>()
            .map_err(|_| JournalError::Projection)?
            <= 0
        {
            return Err(JournalError::Projection);
        }
        result.push(MoneyMovement {
            ordinal: u64::try_from(ordinal).map_err(|_| JournalError::Projection)?,
            purpose: MoneyPurpose::parse(
                row.try_get("purpose")
                    .map_err(|_| JournalError::Projection)?,
            )?,
            reference,
            debit: MoneyEndpoint {
                kind: MoneyLocationKind::parse(
                    row.try_get("debit_kind")
                        .map_err(|_| JournalError::Projection)?,
                )?,
                id: bytes(&row, "debit_id")?,
            },
            credit: MoneyEndpoint {
                kind: MoneyLocationKind::parse(
                    row.try_get("credit_kind")
                        .map_err(|_| JournalError::Projection)?,
                )?,
                id: bytes(&row, "credit_id")?,
            },
            amount_micros: amount,
        });
    }
    Ok(result)
}
// Compare summaries to freshly authenticated movements even after detail expiration.
// PostgreSQL NUMERIC preserves per-purpose sums beyond the individual i128 bound.
fn verify_totals(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: i64,
    movements: &[MoneyMovement],
) -> Result<(), JournalError> {
    let purposes: Vec<_> = movements.iter().map(|row| row.purpose.as_str()).collect();
    let amounts: Vec<_> = movements
        .iter()
        .map(|row| row.amount_micros.as_str())
        .collect();
    let row = client.query_one("WITH expected AS (\
        SELECT purpose,count(*) AS movement_count,sum(amount::numeric) AS amount_micros \
        FROM unnest($3::text[],$4::text[]) AS movement(purpose,amount) GROUP BY purpose), \
        stored AS (SELECT purpose,movement_count,amount_micros FROM babylon_state.money_movement_total_v1 \
        WHERE campaign_id=$1 AND resolve_tick=$2) \
        SELECT NOT EXISTS (SELECT 1 FROM expected FULL JOIN stored USING(purpose) \
        WHERE expected.movement_count IS DISTINCT FROM stored.movement_count \
        OR expected.amount_micros IS DISTINCT FROM stored.amount_micros)",
        &[campaign.as_uuid(), &tick, &purposes, &amounts]).map_err(|_| JournalError::Database)?;
    if !row
        .try_get::<_, bool>(0)
        .map_err(|_| JournalError::Projection)?
    {
        return Err(JournalError::Projection);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Publication {
    Publish,
    PublishAsRead,
    Rebuild,
}

impl MoneyJournalWriter {
    /// Admit a bounded local target. Actual database-owner and schema authority is checked per publication.
    /// # Errors
    /// Refuses an external target or caller-controlled startup options.
    pub fn connect(config: &Config) -> Result<Self, JournalError> {
        crate::postgres_catalog::validate_connection_target(config)
            .map_err(|_| JournalError::Target)?;
        Ok(Self {
            config: config.clone(),
        })
    }
    pub(super) fn require_target(
        &self,
        observer: &ObserverEconomyReader,
    ) -> Result<(), JournalError> {
        // A different credential may read, but the source and writer must name the same server/database.
        if self.config.get_hosts() != observer.config.get_hosts()
            || self.config.get_ports() != observer.config.get_ports()
            || self.config.get_dbname() != observer.config.get_dbname()
        {
            return Err(JournalError::TargetMismatch);
        }
        Ok(())
    }

    /// Publish one freshly authenticated committed period; identical rows are idempotent.
    /// # Errors
    /// Refuses unauthenticated receipts, different targets, non-owner authority or storage drift.
    pub fn publish(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
    ) -> Result<PublishReport, JournalError> {
        self.publish_with_cursor(observer, campaign, period, &mut None)
    }
    /// Publish the next period while reusing freshly reauthenticated receipt history.
    /// The caller's cursor advances only after the journal transaction commits.
    /// # Errors
    /// Refuses the same authority and source failures as publication.
    pub fn publish_with_cursor(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<PublishReport, JournalError> {
        self.write(observer, campaign, period, Publication::Publish, cursor)
    }
    /// Publish the period that `cursor` was read from a moment ago, for its view, without reading it again. A cursor of
    /// any other period is used as `publish_with_cursor` does.
    /// # Errors
    /// Refuses the same authority and source failures as publication, a period that has changed since among them.
    pub(super) fn publish_as_read(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<PublishReport, JournalError> {
        self.write(
            observer,
            campaign,
            period,
            Publication::PublishAsRead,
            cursor,
        )
    }
    /// Store the rows that the turn which closed the period worked out, for the game that played it.
    /// # Errors
    /// Refuses a period that has changed since, non-owner authority or storage drift.
    pub(super) fn publish_handed(
        &self,
        founding: &JournalFounding,
        records: &PeriodRecords,
    ) -> Result<PublishReport, JournalError> {
        let period = records.period.identity.resolve_tick();
        let _publication = Timing::start(Stage::JournalPublication, period);
        self.store(founding, records, Publication::Publish)
    }
    /// Replace derived facts from freshly authenticated source, including permanent historical totals.
    /// Old detail is reconstructed for the transaction and pruned again to the latest thirteen source periods.
    /// # Errors
    /// Refuses the same authority and source failures as publication.
    pub fn rebuild(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
    ) -> Result<PublishReport, JournalError> {
        self.rebuild_with_cursor(observer, campaign, period, &mut None)
    }
    /// Rebuild the next period while reusing freshly reauthenticated receipt history.
    /// The caller's cursor advances only after the journal transaction commits.
    /// # Errors
    /// Refuses the same authority and source failures as rebuild.
    pub fn rebuild_with_cursor(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<PublishReport, JournalError> {
        self.write(observer, campaign, period, Publication::Rebuild, cursor)
    }
    fn write(
        &self,
        observer: &ObserverEconomyReader,
        campaign: CampaignId,
        period: u64,
        operation: Publication,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<PublishReport, JournalError> {
        let _publication = Timing::start(Stage::JournalPublication, period);
        self.require_target(observer)?;
        let source_timing = Timing::start(Stage::JournalSource, period);
        let mut candidate = cursor.clone();
        let purpose = match operation {
            Publication::Publish | Publication::Rebuild => ReceiptPurpose::Publication,
            Publication::PublishAsRead => ReceiptPurpose::PublicationAsRead,
        };
        let (founding, records) =
            labor_source::period(observer, campaign, period, &mut candidate, purpose)?;
        drop(source_timing);
        let report = self.store(&founding, &records, operation)?;
        *cursor = candidate;
        Ok(report)
    }

    /// Store the rows of one period in one transaction. A period whose detail has expired already, as one that
    /// waited more than a year of play, stores only what is kept for good.
    fn store(
        &self,
        founding: &JournalFounding,
        records: &PeriodRecords,
        operation: Publication,
    ) -> Result<PublishReport, JournalError> {
        let source = &records.period;
        let campaign = source.campaign_id;
        let period = source.identity.resolve_tick();
        let tick = i64::try_from(period).map_err(|_| JournalError::Range)?;
        let evidence = PaymentEvidence::of(records)?;
        let mut client = crate::current_schema::bounded_config(&self.config)
            .connect(NoTls)
            .map_err(|_| JournalError::Database)?;
        let mut tx = begin_publication(&mut client)?;
        let existing = tx.query_opt("SELECT movement_sha256,movement_count,payment_count,payment_sha256,detail_retained FROM babylon_state.money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2", &[campaign.as_uuid(), &tick]).map_err(|_| JournalError::Database)?;
        let (mode, retained) = publication_admission(operation, existing.as_ref())?;
        let changed = mode != Admission::Verify;
        // Verification reads what the period kept. New detail is stored only while its period keeps any.
        let detail = if changed {
            tick > retention_cutoff(&mut tx, campaign)?
        } else {
            retained
        };
        // A withdrawn payment can leave its account in the period's reference roster.
        // Release the period's children before repairing the shared account directory.
        // The ordinary FK continues to protect references held by any other period.
        if operation == Publication::Rebuild && existing.is_some() {
            remove_period(&mut tx, campaign, tick)?;
        }
        let site_keys = {
            let _accounts = Timing::start(Stage::JournalAccounts, period);
            let keys = super::site_storage_keys::admit(&mut tx, source, &founding.sites, mode)?;
            super::company_dimensions::publish(&mut tx, source, founding.companies.as_ref(), mode)?;
            payment_storage::accounts(&mut tx, records, mode)?;
            keys
        };
        let payments_timing = Timing::start(Stage::JournalPayments, period);
        if let Some(existing) = existing.filter(|_| operation != Publication::Rebuild) {
            evidence.verify(&mut tx, records, &existing)?;
        }
        if changed {
            if detail {
                // Deferred FK permits staging all detail and SQL totals before the publication marker.
                super::custody_storage::insert(&mut tx, records, tick)?;
            }
            insert_totals(&mut tx, campaign, tick, &records.movements)?;
        }
        drop(payments_timing);
        let site =
            store_statements_and_labor(&mut tx, founding, records, &site_keys, mode, detail)?;
        let commit_timing = Timing::start(Stage::JournalCommit, period);
        let binding = pin_after_pruning(&mut tx, source, tick)?;
        if changed {
            tx.execute("INSERT INTO babylon_state.money_journal_period_v1 (campaign_id,resolve_tick,journal_version,tick_content_hash,envelope_digest,schema_sha256,foundation_sha256,content_sha256,source_identity_bytes,receipt_sha256,movement_sha256,movement_count,detail_retained,payment_sha256,payment_count,site_accounting_sha256,site_monetary_books,site_count,site_stock_count,site_accounting_directory) \
                VALUES ($1,$2,1,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19)", &[campaign.as_uuid(), &tick,
                    &source.identity.tick_content_hash().as_bytes().as_slice(), &binding.envelope.as_slice(), &crate::current_schema_sha256().as_slice(),
                    &source.identity.foundation_digest().as_slice(), &binding.content.as_slice(), &source.identity.canonical_bytes(),
                    &source.identity.receipt_digest().as_slice(), &evidence.movements.as_slice(), &evidence.movement_count, &(detail && binding.detail_retained),&evidence.payments.as_slice(),&evidence.payment_count,
                    &site.digest.as_slice(),&site.monetary,&site.sites,&site.stocks,&site.directory]).map_err(|_| JournalError::Database)?;
            super::publication_watch::notify(&mut tx)?;
        } else {
            verify_period(
                &mut tx,
                source,
                &evidence.movements,
                evidence.movement_count,
            )?;
        }
        tx.commit().map_err(|_| JournalError::Database)?;
        drop(commit_timing);
        Ok(PublishReport {
            period,
            movement_count: u64::try_from(evidence.movement_count)
                .map_err(|_| JournalError::Range)?,
            changed,
        })
    }
}

/// What a period's marker says of its payments.
struct PaymentEvidence {
    movements: [u8; 32],
    movement_count: i64,
    payments: [u8; 32],
    payment_count: i64,
}

impl PaymentEvidence {
    fn of(records: &PeriodRecords) -> Result<Self, JournalError> {
        Ok(Self {
            movements: digest(&records.movements),
            movement_count: i64::try_from(records.movements.len())
                .map_err(|_| JournalError::Range)?,
            payments: payment_storage::fingerprint(&records.settlements, &records.movements)?,
            payment_count: i64::try_from(records.settlements.len())
                .map_err(|_| JournalError::Range)?,
        })
    }

    /// Compare a stored period with the same period worked out again.
    fn verify(
        &self,
        tx: &mut Transaction<'_>,
        records: &PeriodRecords,
        existing: &Row,
    ) -> Result<(), JournalError> {
        let campaign = records.period.campaign_id;
        let tick = i64::try_from(records.period.identity.resolve_tick())
            .map_err(|_| JournalError::Range)?;
        let retained: bool = existing
            .try_get("detail_retained")
            .map_err(|_| JournalError::Projection)?;
        if bytes(existing, "payment_sha256")? != self.payments
            || existing
                .try_get::<_, i64>("payment_count")
                .map_err(|_| JournalError::Projection)?
                != self.payment_count
            || bytes(existing, "movement_sha256")? != self.movements
            || existing
                .try_get::<_, i64>("movement_count")
                .map_err(|_| JournalError::Projection)?
                != self.movement_count
            || (retained && rows(tx, campaign, tick)? != records.movements)
        {
            return Err(JournalError::Projection);
        }
        if retained {
            super::custody_storage::verify_payers(tx, records, tick)?;
        }
        verify_totals(tx, campaign, tick, &records.movements)
    }
}

/// The sum of each purpose, which is kept when the movements behind it expire.
fn insert_totals(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    tick: i64,
    movements: &[MoneyMovement],
) -> Result<(), JournalError> {
    let purposes: Vec<_> = movements.iter().map(|row| row.purpose.as_str()).collect();
    let amounts: Vec<_> = movements
        .iter()
        .map(|row| row.amount_micros.as_str())
        .collect();
    tx.execute(
        "INSERT INTO babylon_state.money_movement_total_v1 (campaign_id,resolve_tick,purpose,movement_count,amount_micros)
         SELECT $1,$2,purpose,count(*),sum(amount::numeric)
         FROM unnest($3::text[],$4::text[]) AS movement(purpose,amount) GROUP BY purpose",
        &[campaign.as_uuid(), &tick, &purposes, &amounts],
    )
    .map_err(|_| JournalError::Database)?;
    Ok(())
}

/// The last period of the campaign that has its records; zero where none has.
pub(crate) fn newest_recorded(client: &mut Client, campaign: CampaignId) -> Result<u64, Error> {
    let newest: i64 = client
        .query_one(
            "SELECT COALESCE(max(resolve_tick),0) FROM babylon_state.money_journal_period_v1 WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )?
        .try_get(0)?;
    // The table holds no period before the first.
    Ok(u64::try_from(newest).unwrap_or(0))
}

/// What the stored records of `tail` leave the next period to go on from; none while they aren't stored.
pub(super) fn stored_carry(
    config: &Config,
    campaign: CampaignId,
    tail: &IdentifiedMaterialTick,
) -> Result<Option<StoredCarry>, JournalError> {
    let tick = i64::try_from(tail.resolve_tick()).map_err(|_| JournalError::Range)?;
    let mut client = crate::current_schema::bounded_config(config)
        .connect(NoTls)
        .map_err(|_| JournalError::Database)?;
    let row = client
        .query_opt(
            "SELECT l.sha256,l.checkpoint_bytes,c.checkpoint_sha256,b.checkpoint_bytes AS company_bytes
             FROM babylon_state.money_journal_period_v1 p
             JOIN babylon_state.labor_checkpoint_v1 l USING (campaign_id,resolve_tick)
             LEFT JOIN babylon_state.company_accounting_period_v1 c USING (campaign_id,resolve_tick)
             LEFT JOIN babylon_state.company_accounting_checkpoint_v1 b USING (campaign_id,resolve_tick)
             WHERE p.campaign_id=$1 AND p.resolve_tick=$2 AND p.source_identity_bytes=$3",
            &[campaign.as_uuid(), &tick, &tail.canonical_bytes()],
        )
        .map_err(|_| JournalError::Database)?;
    let Some(row) = row else { return Ok(None) };
    let company: Option<Vec<u8>> = row
        .try_get("company_bytes")
        .map_err(|_| JournalError::Projection)?;
    Ok(Some(StoredCarry {
        labor: (
            row.try_get("checkpoint_bytes")
                .map_err(|_| JournalError::Projection)?,
            bytes(&row, "sha256")?,
        ),
        company: company
            .map(|stored| Ok((stored, bytes(&row, "checkpoint_sha256")?)))
            .transpose()?,
    }))
}

fn remove_detail(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    periods: RangeInclusive<i64>,
) -> Result<(), JournalError> {
    let has_nodes = tx
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM babylon_state.labor_node_block_v1
             WHERE campaign_id=$1 AND resolve_tick BETWEEN $2 AND $3)",
            &[campaign.as_uuid(), periods.start(), periods.end()],
        )
        .and_then(|row| row.try_get::<_, bool>(0))
        .map_err(|_| JournalError::Database)?;
    if has_nodes {
        tx.batch_execute(include_str!("labor_prune_statistics.sql"))
            .map_err(|_| JournalError::Database)?;
    }
    // Each statement finishes before deleting the referenced rows. FK cascades
    // therefore find no live movement edges when the period nodes and their positions retire.
    for table in [
        "labor_movement_block_v1",
        "labor_movement_roster_v1",
        "money_movement_block_v1",
        "money_movement_account_v1",
    ] {
        let sql = format!(
            "DELETE FROM babylon_state.{table} WHERE campaign_id=$1 AND resolve_tick BETWEEN $2 AND $3"
        );
        tx.execute(&sql, &[campaign.as_uuid(), periods.start(), periods.end()])
            .map_err(|_| JournalError::Database)?;
    }
    tx.execute(
        include_str!("labor_node_prune.sql"),
        &[campaign.as_uuid(), periods.start(), periods.end()],
    )
    .map_err(|_| JournalError::Database)?;
    Ok(())
}

fn remove_period(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    tick: i64,
) -> Result<(), JournalError> {
    remove_detail(tx, campaign, tick..=tick)?;
    for table in [
        "site_stock_block_v1",
        "site_statement_block_v1",
        "money_journal_period_v1",
    ] {
        let sql =
            format!("DELETE FROM babylon_state.{table} WHERE campaign_id=$1 AND resolve_tick=$2");
        tx.execute(&sql, &[campaign.as_uuid(), &tick])
            .map_err(|_| JournalError::Database)?;
    }
    Ok(())
}

fn publication_admission(
    operation: Publication,
    existing: Option<&Row>,
) -> Result<(Admission, bool), JournalError> {
    let mode = match (operation, existing) {
        (Publication::Rebuild, _) => Admission::Rebuild,
        (Publication::Publish | Publication::PublishAsRead, None) => Admission::Insert,
        (Publication::Publish | Publication::PublishAsRead, Some(_)) => Admission::Verify,
    };
    let retained = existing
        .map(|row| row.try_get::<_, bool>("detail_retained"))
        .transpose()
        .map_err(|_| JournalError::Projection)?
        .unwrap_or(true);
    Ok((mode, retained))
}

fn store_statements_and_labor(
    tx: &mut Transaction<'_>,
    founding: &JournalFounding,
    records: &PeriodRecords,
    site_keys: &BTreeMap<SiteId, i32>,
    mode: Admission,
    detail: bool,
) -> Result<SiteBinding, JournalError> {
    let source = &records.period;
    let period = source.identity.resolve_tick();
    let site = {
        let _timing = Timing::start(Stage::JournalSiteStatements, period);
        statement_storage::publish(tx, records, &founding.sites, site_keys, mode)?
    };
    {
        let _timing = Timing::start(Stage::JournalCompanyStatements, period);
        super::company_books::publish(tx, source, records.company.as_ref(), mode, detail)?;
    }
    super::share_prices::publish(tx, source, records.shares.as_ref(), mode)?;
    {
        let _timing = Timing::start(Stage::JournalLabor, period);
        labor_storage::publish(tx, source, &records.labor, mode, detail)?;
    }
    Ok(site)
}

fn begin_publication(client: &mut Client) -> Result<Transaction<'_>, JournalError> {
    // READ COMMITTED gets a fresh snapshot after the serialization lock, so concurrent identical
    // publishers observe the first committed marker rather than failing on a stale snapshot.
    let mut tx = client
        .build_transaction()
        .isolation_level(IsolationLevel::ReadCommitted)
        .read_only(false)
        .start()
        .map_err(|_| JournalError::Database)?;
    tx.batch_execute(
        "SET LOCAL statement_timeout='120s'; SET LOCAL idle_in_transaction_session_timeout='120s'",
    )
    .map_err(|_| JournalError::Database)?;
    tx.query_one(
        "SELECT pg_catalog.pg_advisory_xact_lock($1)",
        &[&JOURNAL_LOCK_KEY],
    )
    .map_err(|_| JournalError::Database)?;
    crate::current_schema::require_current_schema(&mut tx).map_err(|_| JournalError::Schema)?;
    Ok(tx)
}

struct JournalBinding {
    content: [u8; 32],
    envelope: [u8; 32],
    detail_retained: bool,
}

fn pin_after_pruning(
    tx: &mut Transaction<'_>,
    source: &RecordedPeriod,
    tick: i64,
) -> Result<JournalBinding, JournalError> {
    let campaign = source.campaign_id;
    let mut cutoff = retention_cutoff(tx, campaign)?;
    loop {
        prune_money_journal_detail(tx, campaign, cutoff)?;
        // The period's own rows stay as they are until the commit. The campaign's row is left to the runtime, which
        // locks it to save a turn or an order: the checks at this commit read every period that keeps its detail and
        // can take longer than a save waits. A turn saved meanwhile only means that the oldest detail goes with the
        // next publication. A savepoint releases these locks if the tail moved before them.
        let mut pin = tx.transaction().map_err(|_| JournalError::Database)?;
        let binding = pin.query_opt("SELECT f.foundation_sha256,f.content_sha256,m.identity_bytes,t.tick_content_hash,t.envelope_digest \
            FROM babylon_state.material_campaign_foundation_v3 f JOIN babylon_state.material_tick_v3 m USING(campaign_id) \
            JOIN babylon_state.tick_commit t USING(campaign_id,resolve_tick) WHERE f.campaign_id=$1 AND m.resolve_tick=$2 \
            FOR SHARE OF m,t FOR KEY SHARE OF f", &[source.campaign_id.as_uuid(), &tick]).map_err(|_| JournalError::Database)?.ok_or(JournalError::SourceChanged)?;
        if bytes(&binding, "foundation_sha256")? != source.identity.foundation_digest()
            || binding
                .try_get::<_, Vec<u8>>("identity_bytes")
                .map_err(|_| JournalError::Projection)?
                != source.identity.canonical_bytes()
            || bytes(&binding, "tick_content_hash")?
                != *source.identity.tick_content_hash().as_bytes()
        {
            return Err(JournalError::SourceChanged);
        }
        let pinned_cutoff = retention_cutoff(&mut pin, campaign)?;
        if pinned_cutoff < cutoff {
            return Err(JournalError::SourceChanged);
        }
        if pinned_cutoff == cutoff {
            let binding = JournalBinding {
                content: bytes(&binding, "content_sha256")?,
                envelope: bytes(&binding, "envelope_digest")?,
                detail_retained: tick > cutoff,
            };
            pin.commit().map_err(|_| JournalError::Database)?;
            return Ok(binding);
        }
        pin.rollback().map_err(|_| JournalError::Database)?;
        cutoff = pinned_cutoff;
    }
}

fn retention_cutoff(tx: &mut Transaction<'_>, campaign: CampaignId) -> Result<i64, JournalError> {
    let latest: i64 = tx
        .query_one(
            "SELECT max(resolve_tick) FROM babylon_state.tick_commit WHERE campaign_id=$1",
            &[campaign.as_uuid()],
        )
        .map_err(|_| JournalError::Database)?
        .try_get(0)
        .map_err(|_| JournalError::Projection)?;
    Ok((latest - KEEP_PERIODS).max(0))
}

pub(super) fn open_observer(observer: &ObserverEconomyReader) -> Result<Client, JournalError> {
    if observer.visibility != ObserverVisibility::FullObserver {
        return Err(JournalError::Authority);
    }
    open_reader(observer)
}

/// Open what either reader may see, under the reader's own authority.
pub(super) fn open_reader(reader: &ObserverEconomyReader) -> Result<Client, JournalError> {
    let mut client = crate::current_schema::bounded_config(&reader.config)
        .connect(NoTls)
        .map_err(|_| JournalError::Database)?;
    crate::observer_reader::confine_authority(&mut client, reader.visibility)
        .map_err(JournalError::Observer)?;
    Ok(client)
}
fn verify_period(
    client: &mut impl GenericClient,
    source: &RecordedPeriod,
    movement_digest: &[u8; 32],
    movement_count: i64,
) -> Result<(), JournalError> {
    let tick = i64::try_from(source.identity.resolve_tick()).map_err(|_| JournalError::Range)?;
    let row = client.query_opt("SELECT source_identity_bytes,receipt_sha256,movement_sha256,movement_count FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2", &[source.campaign_id.as_uuid(), &tick]).map_err(|_| JournalError::Database)?.ok_or(JournalError::CoverageAbsent)?;
    if row
        .try_get::<_, Vec<u8>>("source_identity_bytes")
        .map_err(|_| JournalError::Projection)?
        != source.identity.canonical_bytes()
        || bytes(&row, "receipt_sha256")? != source.identity.receipt_digest()
        || bytes(&row, "movement_sha256")? != *movement_digest
        || row
            .try_get::<_, i64>("movement_count")
            .map_err(|_| JournalError::Projection)?
            != movement_count
    {
        return Err(JournalError::Projection);
    }
    Ok(())
}

fn totals(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    first: i64,
    last: i64,
) -> Result<Vec<MoneyTotal>, JournalError> {
    let mut result = Vec::new();
    for row in client.query("SELECT purpose,sum(movement_count)::bigint AS movement_count,sum(amount_micros)::text AS amount_micros \
        FROM public.v_observer_money_movement_total_v1 WHERE campaign_id=$1 AND resolve_tick BETWEEN $2 AND $3 GROUP BY purpose ORDER BY purpose COLLATE pg_catalog.\"C\"", &[campaign.as_uuid(), &first, &last]).map_err(|_| JournalError::Database)? {
        let count: i64 = row.try_get("movement_count").map_err(|_| JournalError::Projection)?;
        result.push(MoneyTotal { purpose: MoneyPurpose::parse(row.try_get("purpose").map_err(|_| JournalError::Projection)?)?,
            movement_count: u64::try_from(count).map_err(|_| JournalError::Range)?, amount_micros: row.try_get("amount_micros").map_err(|_| JournalError::Projection)? });
    }
    Ok(result)
}
impl ObserverEconomyReader {
    /// Read retained SQL detail; only pruned historical detail reopens authenticated receipts.
    /// # Errors
    /// Refuses preview authority, missing coverage and inconsistent published/source evidence.
    pub fn money_movements(
        &self,
        campaign: CampaignId,
        period: u64,
    ) -> Result<Vec<MoneyMovement>, JournalError> {
        if period == 0 {
            return Err(JournalError::Range);
        }
        let tick = i64::try_from(period).map_err(|_| JournalError::Range)?;
        let mut client = open_observer(self)?;
        let mut tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| JournalError::Database)?;
        // A period whose detail is gone is rebuilt from its receipts while this transaction waits.
        tx.batch_execute(crate::observer_reader::MATERIAL_READ_TRANSACTION_OPTIONS)
            .map_err(|_| JournalError::Database)?;
        let marker = tx.query_opt("SELECT movement_sha256,movement_count,detail_retained,source_identity_bytes,receipt_sha256 FROM public.v_observer_money_journal_period_v1 WHERE campaign_id=$1 AND resolve_tick=$2", &[campaign.as_uuid(), &tick]).map_err(|_| JournalError::Database)?.ok_or(JournalError::CoverageAbsent)?;
        let retained: bool = marker
            .try_get("detail_retained")
            .map_err(|_| JournalError::Projection)?;
        let result = if retained {
            rows(&mut tx, campaign, tick)?
        } else {
            let source = self
                .committed_material_receipts(campaign, period)
                .map_err(JournalError::Observer)?;
            if marker
                .try_get::<_, Vec<u8>>("source_identity_bytes")
                .map_err(|_| JournalError::Projection)?
                != source.identity.canonical_bytes()
                || bytes(&marker, "receipt_sha256")? != source.identity.receipt_digest()
            {
                return Err(JournalError::SourceChanged);
            }
            model::derive_movements(&source)?
        };
        if bytes(&marker, "movement_sha256")? != digest(&result)
            || marker
                .try_get::<_, i64>("movement_count")
                .map_err(|_| JournalError::Projection)?
                != i64::try_from(result.len()).map_err(|_| JournalError::Range)?
        {
            return Err(JournalError::Projection);
        }
        tx.commit().map_err(|_| JournalError::Database)?;
        Ok(result)
    }
    /// The newest period before `before` whose records are written, and none where none are.
    /// # Errors
    /// Refuses preview authority and an unreadable journal.
    pub fn newest_recorded_period(
        &self,
        campaign: CampaignId,
        before: u64,
    ) -> Result<Option<u64>, JournalError> {
        let before = i64::try_from(before).map_err(|_| JournalError::Range)?;
        let newest: Option<i64> = open_observer(self)?
            .query_one(
                "SELECT max(resolve_tick) FROM public.v_observer_money_journal_period_v1
                 WHERE campaign_id=$1 AND resolve_tick < $2",
                &[campaign.as_uuid(), &before],
            )
            .and_then(|row| row.try_get(0))
            .map_err(|_| JournalError::Database)?;
        newest
            .map(|period| u64::try_from(period).map_err(|_| JournalError::Range))
            .transpose()
    }
    /// Aggregate SQL facts across completely published periods without reopening packed receipts.
    /// Reservations and cancellations remain separate purposes and never become second sales.
    /// # Errors
    /// Refuses coverage gaps, preview authority, stale source markers or invalid period arguments.
    pub fn money_totals(
        &self,
        campaign: CampaignId,
        first: u64,
        last: u64,
    ) -> Result<Vec<MoneyTotal>, JournalError> {
        if first == 0 || last < first {
            return Err(JournalError::Range);
        }
        let first_tick = i64::try_from(first).map_err(|_| JournalError::Range)?;
        let last_tick = i64::try_from(last).map_err(|_| JournalError::Range)?;
        let wanted = last_tick
            .checked_sub(first_tick)
            .and_then(|v| v.checked_add(1))
            .ok_or(JournalError::Range)?;
        let mut client = open_observer(self)?;
        let mut tx = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| JournalError::Database)?;
        let coverage = tx.query_one("SELECT count(*) AS covered,coalesce(bool_and(p.movement_count=coalesce(t.n,0)),true) AS complete \
            FROM public.v_observer_money_journal_period_v1 p LEFT JOIN \
            (SELECT resolve_tick,sum(movement_count) AS n FROM public.v_observer_money_movement_total_v1 WHERE campaign_id=$1 AND resolve_tick BETWEEN $2 AND $3 GROUP BY resolve_tick) t USING(resolve_tick) \
            WHERE p.campaign_id=$1 AND p.resolve_tick BETWEEN $2 AND $3", &[campaign.as_uuid(), &first_tick, &last_tick]).map_err(|_| JournalError::Database)?;
        if coverage
            .try_get::<_, i64>("covered")
            .map_err(|_| JournalError::Projection)?
            != wanted
        {
            return Err(JournalError::CoverageAbsent);
        }
        if !coverage
            .try_get::<_, bool>("complete")
            .map_err(|_| JournalError::Projection)?
        {
            return Err(JournalError::Projection);
        }
        let result = totals(&mut tx, campaign, first_tick, last_tick)?;
        tx.commit().map_err(|_| JournalError::Database)?;
        Ok(result)
    }
}
