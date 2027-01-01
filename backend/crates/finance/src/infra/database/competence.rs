use std::collections::{BTreeMap, BTreeSet, HashMap};

use async_trait::async_trait;
use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::{ActionPerformed, EventEnvelope, WithholdingCompetenceStale};
use shared_kernel::period_lock::share_periods;
use shared_kernel::{Caller, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::monthly_withholding_repository::MonthRow;
use super::title_repository::month_guides;
use super::unit_of_work::{apply_months, enqueue, referenced_installments, withheld_on};
use super::withholding_notices::write_notices;
use super::{conflict, corrupt};
use crate::application::repositories::traits::competence_mover::{
    ApplyRequest, CompetenceMover, PlanRequest, Planned, RecomputeScope, Recomputed,
    RefreshRequest, Refreshed,
};
use crate::application::repositories::traits::competence_reader::CompetenceReader;
use crate::application::repositories::traits::unit_of_work::{
    GuideExit, MonthPayable, MonthlyWithholdingChange,
};
use crate::application::usecases::period_lock::refusal_of;
use crate::application::usecases::withholding::{
    GUIDE_REVERSAL_ACTIVE, SECOND_GUIDE_ACTIVE, guide_reversal_action, months_json,
};
use crate::application::usecases::withholding_competence::{
    CompetenceAudit, CompetenceTrigger, competence_action, plan_digest,
};
use crate::enterprise::entities::monthly_withholding::{
    MonthGuide, MonthlyWithholding, MonthlyWithholdingRecord, adjusted_due_date, describe,
    receiving_guide,
};
use crate::enterprise::entities::offset::{GuideLeft, Offset};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::competence::{
    Competence, CompetenceSource, CompetenceWarning, DocumentKeys, FiscalDate, IgnoredNote,
    PendingCompetence, PendingReason, Resolved, WarningCode, key_month, keys_in_name, resolve,
};
use crate::enterprise::value_objects::competence_plan::{
    ApartAmount, Plan, PlanItem, PlanMode, PlanMonth, PlanPurchase, plan,
};
use crate::enterprise::value_objects::period_touch::ClosedPeriod;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;

const BATCH: usize = 500;
pub(super) const MAX_SCOPE: i64 = 5_000;

type Sources = HashMap<Uuid, (Vec<FiscalDate>, Vec<DocumentKeys>)>;

fn bad(message: &str) -> RepositoryError {
    corrupt(shared_kernel::DomainError::Invalid {
        field: "competence",
        message: message.to_string(),
    })
}

pub(super) fn warnings_json(warnings: &[CompetenceWarning]) -> Value {
    json!(
        warnings
            .iter()
            .map(|warning| json!({
                "code": warning.code().as_str(),
                "months": warning.months(),
            }))
            .collect::<Vec<_>>()
    )
}

fn warnings_of(value: &Value) -> Result<Vec<CompetenceWarning>, RepositoryError> {
    let Some(items) = value.as_array() else {
        return Err(bad("Avisos da competência inválidos."));
    };
    items
        .iter()
        .map(|item| {
            let code = item
                .get("code")
                .and_then(Value::as_str)
                .and_then(WarningCode::from_text)
                .ok_or_else(|| bad("Aviso da competência inválido."))?;
            let months: Vec<NaiveDate> =
                serde_json::from_value(item.get("months").cloned().unwrap_or(Value::Array(vec![])))
                    .map_err(|_| bad("Meses do aviso inválidos."))?;
            Ok(CompetenceWarning::new(code, &months))
        })
        .collect()
}

pub(super) fn competence_of(
    month: NaiveDate,
    source: &str,
    pending: Option<NaiveDate>,
    reason: Option<&str>,
    warnings: &Value,
) -> Result<Competence, RepositoryError> {
    let pending = match (pending, reason) {
        (Some(month), Some(reason)) => Some(
            PendingCompetence::new(month, reason.parse::<PendingReason>().map_err(corrupt)?)
                .map_err(corrupt)?,
        ),
        _ => None,
    };
    Competence::restore(
        month,
        source.parse::<CompetenceSource>().map_err(corrupt)?,
        pending,
        warnings_of(warnings)?,
    )
    .map_err(corrupt)
}

pub(super) async fn try_lock_shared(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT pg_try_advisory_xact_lock_shared(
           hashtextextended('finance-wh-competence:' || $1::text, 0))",
    )
    .bind(company_id)
    .fetch_one(&mut *conn)
    .await?)
}

async fn lock_exclusive(conn: &mut PgConnection, company_id: Uuid) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('finance-wh-competence:' || $1::text, 0))",
    )
    .bind(company_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The purchases whose producer payable is among the titles.
pub(super) async fn purchases_behind_titles(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    if title_ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT origin_id FROM finance.titles
         WHERE company_id = $1 AND id = ANY($2) AND origin = 'purchase' AND origin_id IS NOT NULL
         ORDER BY origin_id",
    )
    .bind(company_id)
    .bind(title_ids)
    .fetch_all(&mut *conn)
    .await?)
}

/// The purchases behind the document's visible links (its links to their producer payables).
pub(super) async fn purchases_of_document(
    conn: &mut PgConnection,
    company_id: Uuid,
    document_id: Uuid,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT t.origin_id FROM finance.document_visible_links l
         JOIN finance.titles t ON t.id = l.owner_title_id AND t.company_id = l.company_id
         WHERE l.company_id = $1 AND l.document_id = $2 AND t.origin = 'purchase'
           AND t.origin_id IS NOT NULL
         ORDER BY t.origin_id",
    )
    .bind(company_id)
    .bind(document_id)
    .fetch_all(&mut *conn)
    .await?)
}

/// The titles a document's targets name (a settlement's title included).
pub(super) async fn titles_of_targets(
    conn: &mut PgConnection,
    company_id: Uuid,
    title_ids: &[Uuid],
    settlement_ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    let mut ids = title_ids.to_vec();
    if !settlement_ids.is_empty() {
        ids.extend(
            sqlx::query_scalar::<_, Uuid>(
                "SELECT title_id FROM finance.settlements WHERE company_id = $1 AND id = ANY($2)",
            )
            .bind(company_id)
            .bind(settlement_ids)
            .fetch_all(&mut *conn)
            .await?,
        );
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}

#[derive(sqlx::FromRow)]
struct FiscalRow {
    purchase_id: Uuid,
    invoice_id: Uuid,
    issued_on: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct DocumentRow {
    purchase_id: Uuid,
    document_id: Uuid,
    access_key: Option<String>,
    original_name: Option<String>,
    issued_on: Option<NaiveDate>,
}

/// Every source of the purchases (ADR 0028 D2 and the user's F-3), always filtered by company.
/// The original name is read only to find a key: never logged, audited, or answered.
async fn sources(
    conn: &mut PgConnection,
    company_id: Uuid,
    purchase_ids: &[Uuid],
) -> Result<Sources, RepositoryError> {
    let mut found: Sources = HashMap::new();
    for batch in purchase_ids.chunks(BATCH) {
        for row in sqlx::query_as::<_, FiscalRow>(
            "SELECT DISTINCT p.id AS purchase_id, fn.invoice_id, fn.issued_on
             FROM finance.purchases p
             JOIN finance.fiscal_notes fn
               ON fn.company_id = p.company_id AND fn.direction = 'received'
              AND fn.status = 'active'
              AND ((fn.operation = 'purchase' AND fn.operation_id = p.id)
                OR fn.title_id IN (
                  SELECT t.id FROM finance.titles t
                  WHERE t.company_id = p.company_id AND t.origin = 'purchase'
                    AND t.origin_id = p.id AND t.deleted_at IS NULL))
             WHERE p.company_id = $1 AND p.id = ANY($2)
             ORDER BY p.id, fn.invoice_id",
        )
        .bind(company_id)
        .bind(batch)
        .fetch_all(&mut *conn)
        .await?
        {
            found
                .entry(row.purchase_id)
                .or_default()
                .0
                .push(FiscalDate {
                    invoice_id: row.invoice_id,
                    issued_on: row.issued_on,
                });
        }
        for row in sqlx::query_as::<_, DocumentRow>(
            "SELECT DISTINCT t.origin_id AS purchase_id, d.id AS document_id, di.access_key,
                    v.original_name, di.issued_on
             FROM finance.titles t
             JOIN finance.document_visible_links l
               ON l.owner_title_id = t.id AND l.company_id = t.company_id
             JOIN finance.documents d
               ON d.id = l.document_id AND d.doc_type = 'nota_fiscal' AND d.purged_at IS NULL
             LEFT JOIN finance.document_invoices di ON di.document_id = d.id
             LEFT JOIN finance.document_versions v
               ON v.document_id = d.id AND v.superseded_at IS NULL AND v.purged_at IS NULL
             WHERE t.company_id = $1 AND t.origin = 'purchase' AND t.origin_id = ANY($2)
               AND t.deleted_at IS NULL
             ORDER BY t.origin_id, d.id",
        )
        .bind(company_id)
        .bind(batch)
        .fetch_all(&mut *conn)
        .await?
        {
            found
                .entry(row.purchase_id)
                .or_default()
                .1
                .push(DocumentKeys {
                    document_id: row.document_id,
                    typed_key: row.access_key,
                    original_name: row.original_name,
                    issued_on: row.issued_on,
                });
        }
    }
    Ok(found)
}

/// What a documents write is about to store, before it is written (Delta 3 §1).
#[derive(Debug, Default, Clone)]
pub(super) struct Incoming {
    pub keys: Vec<String>,
    pub names: Vec<String>,
    pub issued_on: Vec<NaiveDate>,
}

/// Delta 4 §1: the union of every month any source gives the purchases, before and after
/// this write, plus their purchase months. Unvalidated: a superset is only more locks.
async fn candidate_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    purchase_ids: &[Uuid],
    incoming: &Incoming,
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    let mut months = BTreeSet::new();
    for (fiscal, documents) in sources(conn, company_id, purchase_ids).await?.values() {
        months.extend(
            fiscal
                .iter()
                .filter_map(|note| note.issued_on)
                .map(first_of_month),
        );
        for document in documents {
            months.extend(document.typed_key.as_deref().and_then(key_month));
            if let Some(name) = document.original_name.as_deref() {
                months.extend(keys_in_name(name).into_iter().filter_map(key_month));
            }
            months.extend(document.issued_on.map(first_of_month));
        }
    }
    months.extend(incoming.keys.iter().filter_map(|key| key_month(key)));
    for name in &incoming.names {
        months.extend(keys_in_name(name).into_iter().filter_map(key_month));
    }
    months.extend(incoming.issued_on.iter().copied().map(first_of_month));
    let purchased: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT date_trunc('month', purchased_on::timestamp)::date
         FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(purchase_ids)
    .fetch_all(&mut *conn)
    .await?;
    months.extend(purchased);
    Ok(months)
}

#[derive(sqlx::FromRow)]
struct PurchaseRow {
    id: Uuid,
    producer_id: Uuid,
    purchased_on: NaiveDate,
    status: String,
    version: i64,
    competence: NaiveDate,
    competence_source: String,
    competence_pending: Option<NaiveDate>,
    competence_pending_reason: Option<String>,
    competence_warnings: Value,
}

#[derive(sqlx::FromRow)]
struct WithholdingRow {
    purchase_id: Uuid,
    tax_id: Uuid,
    amount: Option<i64>,
    status: String,
    guide_title_id: Option<Uuid>,
}

struct LockedPurchase {
    id: Uuid,
    producer_id: Uuid,
    purchased_on: NaiveDate,
    canceled: bool,
    reverted: bool,
    version: i64,
    competence: Competence,
    counted: Vec<(Uuid, i64)>,
    /// What each tax has on each guide; `None` is the month's first.
    on_guides: Vec<(Uuid, Option<Uuid>, i64)>,
    taxes: Vec<Uuid>,
}

/// Locks 4 to 6 taken (or, for the dry run, the same rows read in one snapshot). `closed` are the
/// closed ones among `months`, read under their keys: no move leaves or enters them.
pub(super) struct Locked {
    company_id: Uuid,
    purchases: Vec<LockedPurchase>,
    months: BTreeSet<NaiveDate>,
    closed: BTreeSet<NaiveDate>,
    guide_reversal: bool,
    second_guide: bool,
}

impl Locked {
    pub(super) fn purchase_ids(&self) -> Vec<Uuid> {
        self.purchases.iter().map(|purchase| purchase.id).collect()
    }
}

async fn load_purchases(
    conn: &mut PgConnection,
    company_id: Uuid,
    purchase_ids: &[Uuid],
    for_update: bool,
) -> Result<Vec<LockedPurchase>, RepositoryError> {
    let mut found = Vec::new();
    let query = if for_update {
        "SELECT id, producer_id, purchased_on, status, version,
                COALESCE(competence, date_trunc('month', purchased_on::timestamp)::date)
                  AS competence,
                COALESCE(competence_source, 'purchased_on') AS competence_source,
                competence_pending, competence_pending_reason, competence_warnings
         FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)
         ORDER BY id FOR UPDATE"
    } else {
        "SELECT id, producer_id, purchased_on, status, version,
                COALESCE(competence, date_trunc('month', purchased_on::timestamp)::date)
                  AS competence,
                COALESCE(competence_source, 'purchased_on') AS competence_source,
                competence_pending, competence_pending_reason, competence_warnings
         FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)
         ORDER BY id"
    };
    for batch in purchase_ids.chunks(BATCH) {
        let rows = sqlx::query_as::<_, PurchaseRow>(query)
            .bind(company_id)
            .bind(batch)
            .fetch_all(&mut *conn)
            .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut withholdings: HashMap<Uuid, Vec<WithholdingRow>> = HashMap::new();
        for row in sqlx::query_as::<_, WithholdingRow>(
            "SELECT purchase_id, tax_id, amount, status, guide_title_id
             FROM finance.purchase_withholdings
             WHERE purchase_id = ANY($1) ORDER BY purchase_id, tax_id",
        )
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
        {
            withholdings.entry(row.purchase_id).or_default().push(row);
        }
        let mut parts: HashMap<(Uuid, Uuid), Vec<(Uuid, i64)>> = HashMap::new();
        for (purchase_id, tax_id, guide_id, amount) in sqlx::query_as::<_, (Uuid, Uuid, Uuid, i64)>(
            "SELECT purchase_id, tax_id, guide_title_id, amount
                 FROM finance.purchase_withholding_parts
                 WHERE purchase_id = ANY($1) ORDER BY purchase_id, tax_id, guide_title_id",
        )
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
        {
            parts
                .entry((purchase_id, tax_id))
                .or_default()
                .push((guide_id, amount));
        }
        for row in rows {
            let own = withholdings.remove(&row.id).unwrap_or_default();
            let mut on_guides = Vec::new();
            for withholding in own.iter().filter(|own| own.status == "withheld") {
                let Some(amount) = withholding.amount else {
                    continue;
                };
                let parts = parts
                    .remove(&(row.id, withholding.tax_id))
                    .unwrap_or_default();
                let on_own = amount - parts.iter().map(|(_, amount)| amount).sum::<i64>();
                if on_own > 0 {
                    on_guides.push((withholding.tax_id, withholding.guide_title_id, on_own));
                }
                on_guides.extend(
                    parts
                        .into_iter()
                        .map(|(guide_id, amount)| (withholding.tax_id, Some(guide_id), amount)),
                );
            }
            found.push(LockedPurchase {
                id: row.id,
                producer_id: row.producer_id,
                purchased_on: row.purchased_on,
                canceled: row.status == "canceled",
                reverted: own
                    .iter()
                    .any(|withholding| withholding.status == "reverted"),
                version: row.version,
                competence: competence_of(
                    row.competence,
                    &row.competence_source,
                    row.competence_pending,
                    row.competence_pending_reason.as_deref(),
                    &row.competence_warnings,
                )?,
                counted: own
                    .iter()
                    .filter(|withholding| withholding.status == "withheld")
                    .filter_map(|withholding| Some((withholding.tax_id, withholding.amount?)))
                    .filter(|(_, amount)| *amount > 0)
                    .collect(),
                on_guides,
                taxes: own.iter().map(|withholding| withholding.tax_id).collect(),
            });
        }
    }
    found.sort_by_key(|purchase| purchase.id);
    Ok(found)
}

/// The months among these that the company closed (ADR 0045 D7.2).
pub(super) async fn closed_among(
    conn: &mut PgConnection,
    company_id: Uuid,
    months: &BTreeSet<NaiveDate>,
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    let months: Vec<NaiveDate> = months.iter().copied().collect();
    let closed: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT month FROM finance.month_closes
         WHERE company_id = $1 AND month = ANY($2) AND reopened_at IS NULL",
    )
    .bind(company_id)
    .bind(&months)
    .fetch_all(&mut *conn)
    .await?;
    Ok(closed.into_iter().collect())
}

/// A reversal is dated today, as any other posting: never in a closed month.
async fn refuse_closed_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: NaiveDate,
) -> Result<(), RepositoryError> {
    share_periods(conn, &[(company_id, month)]).await?;
    if closed_among(conn, company_id, &BTreeSet::from([month]))
        .await?
        .is_empty()
    {
        return Ok(());
    }
    Err(refusal_of(ClosedPeriod::Month { month }, None, false))
}

/// The shared keys of every month a move may leave or enter, before any purchase or payable is
/// locked, so a month never closes between the check and the write.
async fn share_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    purchase_ids: &[Uuid],
    candidates: &BTreeSet<NaiveDate>,
) -> Result<(), RepositoryError> {
    let stored: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT COALESCE(competence, date_trunc('month', purchased_on::timestamp)::date)
         FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(purchase_ids)
    .fetch_all(&mut *conn)
    .await?;
    let months: BTreeSet<NaiveDate> = candidates.iter().copied().chain(stored).collect();
    let keys: Vec<(Uuid, NaiveDate)> = months
        .into_iter()
        .map(|month| (company_id, month))
        .collect();
    share_periods(conn, &keys).await
}

async fn lock(
    conn: &mut PgConnection,
    company_id: Uuid,
    purchase_ids: &[Uuid],
    candidates: &BTreeSet<NaiveDate>,
    extra_title_ids: &[Uuid],
    for_update: bool,
) -> Result<Locked, RepositoryError> {
    if for_update {
        share_months(conn, company_id, purchase_ids, candidates).await?;
    }
    let purchases = load_purchases(conn, company_id, purchase_ids, for_update).await?;
    let mut months = candidates.clone();
    months.extend(purchases.iter().map(|purchase| purchase.competence.month()));
    if for_update {
        let keys: Vec<(Uuid, NaiveDate)> =
            months.iter().map(|month| (company_id, *month)).collect();
        share_periods(conn, &keys).await?;
    }
    let closed = closed_among(conn, company_id, &months).await?;
    let mut taxes: Vec<Uuid> = purchases
        .iter()
        .flat_map(|purchase| purchase.taxes.iter().copied())
        .collect();
    taxes.sort();
    taxes.dedup();
    if for_update {
        sqlx::query(
            "SELECT id FROM finance.withholding_taxes
             WHERE company_id = $1 AND id = ANY($2)
             ORDER BY id FOR SHARE",
        )
        .bind(company_id)
        .bind(&taxes)
        .execute(&mut *conn)
        .await?;
        let mut keys_tax = Vec::new();
        let mut keys_month = Vec::new();
        for tax_id in &taxes {
            for month in &months {
                keys_tax.push(*tax_id);
                keys_month.push(*month);
            }
        }
        let month_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT m.id FROM finance.monthly_withholdings m
             JOIN unnest($2::uuid[], $3::date[]) AS k (tax_id, month)
               ON k.tax_id = m.tax_id AND k.month = m.month
             WHERE m.company_id = $1
             ORDER BY m.id
             FOR UPDATE OF m",
        )
        .bind(company_id)
        .bind(&keys_tax)
        .bind(&keys_month)
        .fetch_all(&mut *conn)
        .await?;
        sqlx::query(
            "SELECT id FROM finance.titles
             WHERE company_id = $1 AND (id = ANY($2)
               OR (origin = 'monthly_withholding' AND origin_id = ANY($3) AND deleted_at IS NULL))
             ORDER BY id FOR UPDATE",
        )
        .bind(company_id)
        .bind(extra_title_ids)
        .bind(&month_ids)
        .execute(&mut *conn)
        .await?;
    }
    Ok(Locked {
        company_id,
        purchases,
        months,
        closed,
        guide_reversal: GUIDE_REVERSAL_ACTIVE,
        second_guide: SECOND_GUIDE_ACTIVE,
    })
}

pub(super) struct LockedPlan {
    pub plan: Plan,
    pub ignored: Vec<(Uuid, IgnoredNote)>,
    pub stale: Vec<Uuid>,
    producers: HashMap<Uuid, Uuid>,
    versions: HashMap<Uuid, i64>,
    /// The guides that lose by reversal.
    by_reversal: BTreeSet<Uuid>,
    second_guide: bool,
    today: NaiveDate,
}

/// What these purchases have of the tax on a guide of the month other than the one that receives.
/// One with a value on no guide the month still has is left out, and waits.
fn apart_amounts(
    purchases: &[LockedPurchase],
    (tax_id, month): (Uuid, NaiveDate),
    guides: &[MonthGuide],
    receiving: Option<Uuid>,
) -> Vec<ApartAmount> {
    let Some(receiving) = receiving else {
        return Vec::new();
    };
    let first = guides.first().map(|guide| guide.title.id());
    purchases
        .iter()
        .filter(|purchase| purchase.competence.month() == month)
        .filter_map(|purchase| {
            let mut apart = Vec::new();
            for (_, on, amount) in purchase.on_guides.iter().filter(|(id, ..)| *id == tax_id) {
                let guide = guides
                    .iter()
                    .find(|guide| Some(guide.title.id()) == on.or(first))?;
                if guide.title.id() != receiving {
                    apart.push(ApartAmount {
                        purchase_id: purchase.id,
                        guide: guide.clone(),
                        amount: *amount,
                    });
                }
            }
            Some(apart)
        })
        .flatten()
        .collect()
}

async fn month_inputs(
    conn: &mut PgConnection,
    locked: &Locked,
    keys: &BTreeSet<(Uuid, NaiveDate)>,
) -> Result<Vec<PlanMonth>, RepositoryError> {
    let company_id = locked.company_id;
    let rows = month_rows(conn, company_id, keys).await?;
    let mut inputs = Vec::with_capacity(keys.len());
    for (tax_id, month) in keys {
        let guides = match rows.get(&(*tax_id, *month)) {
            Some(row) => month_guides(conn, company_id, row.id()).await?,
            None => Vec::new(),
        };
        let first = guides.first().map(|guide| guide.title.id());
        let payable = receiving_guide(&guides).cloned();
        let payable_id = payable.as_ref().map(|guide| guide.title.id());
        let (withheld, elsewhere) =
            withheld_on(conn, company_id, *tax_id, *month, first, payable_id).await?;
        let referenced = match payable_id {
            Some(id) => referenced_installments(conn, id).await?,
            None => Vec::new(),
        };
        inputs.push(PlanMonth {
            tax_id: *tax_id,
            month: *month,
            withheld,
            payable,
            referenced,
            elsewhere,
            apart: apart_amounts(&locked.purchases, (*tax_id, *month), &guides, payable_id),
            guide_reversal: locked.guide_reversal,
            second_guide: locked.second_guide,
            guides,
        });
    }
    Ok(inputs)
}

/// Delta 3 §1 step 4: resolves inside the transaction, so it sees this transaction's own
/// writes. A purchase whose month to move into was not locked is left out and goes stale.
async fn plan_locked(
    conn: &mut PgConnection,
    locked: &Locked,
    mode: PlanMode,
    today: NaiveDate,
) -> Result<LockedPlan, RepositoryError> {
    let ids = locked.purchase_ids();
    let mut found = sources(conn, locked.company_id, &ids).await?;
    let mut inputs = Vec::new();
    let mut stale = Vec::new();
    let mut ignored = Vec::new();
    let mut keys: BTreeSet<(Uuid, NaiveDate)> = BTreeSet::new();
    for purchase in &locked.purchases {
        let (fiscal, documents) = found.remove(&purchase.id).unwrap_or_default();
        let resolved = resolve(purchase.purchased_on, today, &fiscal, &documents);
        let undone_held = purchase.canceled && !purchase.counted.is_empty();
        let target = resolved
            .resolution()
            .map(|resolution| resolution.month)
            .filter(|_| !undone_held);
        ignored.extend(resolved.ignored().iter().map(|note| (purchase.id, *note)));
        if target.is_some_and(|month| !locked.months.contains(&month)) {
            stale.push(purchase.id);
            continue;
        }
        if target.is_some() || undone_held {
            for (tax_id, _) in &purchase.counted {
                keys.insert((*tax_id, purchase.competence.month()));
                keys.extend(target.map(|month| (*tax_id, month)));
            }
        }
        let period_closed = locked.closed.contains(&purchase.competence.month())
            || target.is_some_and(|month| locked.closed.contains(&month));
        inputs.push(PlanPurchase {
            id: purchase.id,
            producer_id: purchase.producer_id,
            purchased_on: purchase.purchased_on,
            canceled: purchase.canceled,
            reverted: purchase.reverted,
            period_closed,
            stored: purchase.competence.clone(),
            resolved,
            counted: purchase.counted.clone(),
        });
    }
    let months = month_inputs(conn, locked, &keys).await?;
    let by_reversal = months
        .iter()
        .flat_map(|month| {
            month
                .payable
                .iter()
                .chain(month.apart.iter().map(|apart| &apart.guide))
                .filter(move |guide| guide.moves_by_reversal(month.guide_reversal, mode.forced()))
        })
        .map(|guide| guide.title.id())
        .collect();
    Ok(LockedPlan {
        by_reversal,
        second_guide: locked.second_guide,
        today,
        plan: plan(&inputs, &months, mode),
        ignored,
        stale,
        producers: locked
            .purchases
            .iter()
            .map(|purchase| (purchase.id, purchase.producer_id))
            .collect(),
        versions: locked
            .purchases
            .iter()
            .map(|purchase| (purchase.id, purchase.version))
            .collect(),
    })
}

#[derive(sqlx::FromRow)]
struct TaxRow {
    id: Uuid,
    name: String,
    payee_id: Uuid,
    due_day: i16,
    due_day_adjustment: String,
}

async fn withheld_tax_category(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Option<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM finance.categories
         WHERE company_id = $1 AND system_key = 'withheld_tax' AND deleted_at IS NULL",
    )
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?)
}

async fn month_rows(
    conn: &mut PgConnection,
    company_id: Uuid,
    keys: &BTreeSet<(Uuid, NaiveDate)>,
) -> Result<HashMap<(Uuid, NaiveDate), MonthlyWithholding>, RepositoryError> {
    let taxes: Vec<Uuid> = keys.iter().map(|(tax_id, _)| *tax_id).collect();
    let months: Vec<NaiveDate> = keys.iter().map(|(_, month)| *month).collect();
    Ok(sqlx::query_as::<_, MonthRow>(
        "SELECT m.id, m.company_id, m.tax_id, m.month, m.payee_id, m.due_on
         FROM finance.monthly_withholdings m
         JOIN unnest($2::uuid[], $3::date[]) AS k (tax_id, month)
           ON k.tax_id = m.tax_id AND k.month = m.month
         WHERE m.company_id = $1",
    )
    .bind(company_id)
    .bind(&taxes)
    .bind(&months)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(MonthRow::into_month)
    .map(|month| ((month.tax_id(), month.month()), month))
    .collect())
}

/// What a trigger moved by itself, one notice per purchase, for who cares for the payables.
fn move_notices(
    company_id: Uuid,
    moving: &[&PlanItem],
    taxes: &HashMap<Uuid, TaxRow>,
    audit: &CompetenceAudit,
) -> Vec<WithholdingNotice> {
    moving
        .iter()
        .filter_map(|item| {
            let mut names: Vec<&str> = item
                .amounts
                .iter()
                .filter_map(|(tax_id, _)| taxes.get(tax_id))
                .map(|tax| tax.name.as_str())
                .collect();
            names.sort_unstable();
            Some(WithholdingNotice::new(
                company_id,
                &names,
                WithholdingChange::MonthMoved {
                    purchase_id: item.purchase_id,
                    previous: item.competence,
                    month: item.resolved?,
                },
                audit.requested_by.or(audit.caller.user_id()),
            ))
        })
        .collect()
}

/// Leaves on the `Reverted` amounts of undone purchases only what stays on a paid guide.
async fn take_out_of_reverted(
    conn: &mut PgConnection,
    moving: &[&PlanItem],
) -> Result<(), RepositoryError> {
    let mut purchase_ids = Vec::new();
    let mut tax_ids = Vec::new();
    let mut guide_ids = Vec::new();
    let mut amounts = Vec::new();
    for item in moving {
        for left in &item.leaves {
            if item.reverted.contains(&left.tax_id) {
                purchase_ids.push(item.purchase_id);
                tax_ids.push(left.tax_id);
                guide_ids.push(left.guide_id);
                amounts.push(left.amount);
            }
        }
    }
    if purchase_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE finance.purchase_withholdings w SET amount = w.amount - k.amount
         FROM (SELECT purchase_id, tax_id, SUM(amount)::bigint AS amount
               FROM unnest($1::uuid[], $2::uuid[], $3::bigint[]) AS u (purchase_id, tax_id, amount)
               GROUP BY purchase_id, tax_id) k
         WHERE w.purchase_id = k.purchase_id AND w.tax_id = k.tax_id",
    )
    .bind(&purchase_ids)
    .bind(&tax_ids)
    .bind(&amounts)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM finance.purchase_withholding_parts h
         USING unnest($1::uuid[], $2::uuid[], $3::uuid[]) AS k (purchase_id, tax_id, guide_id)
         WHERE h.purchase_id = k.purchase_id AND h.tax_id = k.tax_id
           AND h.guide_title_id = k.guide_id",
    )
    .bind(&purchase_ids)
    .bind(&tax_ids)
    .bind(&guide_ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Writes the plan: the purchases (each with its version bump), the month rows and payables,
/// and one audit record per purchase changed. Returns false, writing nothing, when a new month
/// payable is needed and the company has no `Impostos retidos` category yet.
async fn write(
    conn: &mut PgConnection,
    company_id: Uuid,
    planned: &LockedPlan,
    audit: &CompetenceAudit,
    category_id: Option<Uuid>,
) -> Result<bool, RepositoryError> {
    let moving: Vec<_> = planned
        .plan
        .items
        .iter()
        .filter(|item| item.moves_money())
        .collect();
    let mut keys: BTreeSet<(Uuid, NaiveDate)> = BTreeSet::new();
    let mut tax_ids: BTreeSet<Uuid> = BTreeSet::new();
    for item in &moving {
        for (tax_id, _) in &item.amounts {
            tax_ids.insert(*tax_id);
            keys.insert((*tax_id, item.competence));
            if let Some(resolved) = item.resolved {
                keys.insert((*tax_id, resolved));
            }
        }
    }
    let category_id = match category_id {
        Some(id) => Some(id),
        None if moving.is_empty() => None,
        None => withheld_tax_category(conn, company_id).await?,
    };
    if !moving.is_empty() && category_id.is_none() {
        return Ok(false);
    }
    let ids: Vec<Uuid> = tax_ids.iter().copied().collect();
    let taxes: HashMap<Uuid, TaxRow> = sqlx::query_as::<_, TaxRow>(
        "SELECT id, name, payee_id, due_day, due_day_adjustment FROM finance.withholding_taxes
         WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| (row.id, row))
    .collect();
    let existing = month_rows(conn, company_id, &keys).await?;
    let month_of =
        |tax_id: Uuid, month: NaiveDate| -> Result<MonthlyWithholding, RepositoryError> {
            if let Some(found) = existing.get(&(tax_id, month)) {
                return Ok(*found);
            }
            let tax = taxes
                .get(&tax_id)
                .ok_or_else(|| conflict("withholding_taxes"))?;
            Ok(MonthlyWithholding::restore(MonthlyWithholdingRecord {
                id: Uuid::now_v7(),
                company_id,
                tax_id,
                month,
                payee_id: tax.payee_id,
                due_on: adjusted_due_date(
                    month,
                    tax.due_day,
                    tax.due_day_adjustment.parse().map_err(corrupt)?,
                ),
            }))
        };
    let mut created: HashMap<(Uuid, NaiveDate), MonthlyWithholding> = HashMap::new();
    let mut per_item: BTreeMap<Uuid, Vec<MonthlyWithholdingChange>> = BTreeMap::new();
    let author = audit.requested_by.or(audit.caller.user_id());
    for item in &moving {
        let (why, reason) = if item.resolved.is_none() {
            (GuideLeft::PurchaseUndone, ReversalReason::PurchaseUndone)
        } else {
            (GuideLeft::MonthMoved, ReversalReason::WithholdingLeftMonth)
        };
        let cause = ReversalCause {
            reason,
            settled_on: planned.today,
            month_closed: false,
            created_by: author,
            offset_id: None,
        };
        for (tax_id, amount) in &item.amounts {
            let tax = taxes
                .get(tax_id)
                .ok_or_else(|| conflict("withholding_taxes"))?;
            let leaving = item
                .leaves
                .iter()
                .filter(|left| left.tax_id == *tax_id)
                .map(|left| (item.competence, -left.amount, left.guide_id));
            let entering = item.resolved.map(|month| (month, *amount, None));
            for (month, delta, guide_id) in leaving.chain(entering) {
                let row = match created.get(&(*tax_id, month)) {
                    Some(row) => *row,
                    None => {
                        let row = month_of(*tax_id, month)?;
                        created.insert((*tax_id, month), row);
                        row
                    }
                };
                per_item
                    .entry(item.purchase_id)
                    .or_default()
                    .push(MonthlyWithholdingChange {
                        purchase_id: item.purchase_id,
                        month: row,
                        delta,
                        payable: category_id.filter(|_| delta > 0).map(|category_id| {
                            MonthPayable {
                                description: describe(&tax.name, month),
                                category_id,
                            }
                        }),
                        exit: guide_id
                            .filter(|guide_id| planned.by_reversal.contains(guide_id))
                            .map(|guide_id| GuideExit {
                                guide_id,
                                offset: Offset::off_guide(
                                    company_id,
                                    item.purchase_id,
                                    -delta,
                                    why,
                                    cause,
                                ),
                            }),
                    });
            }
        }
    }
    for item in planned.plan.changed() {
        let Some(after) = &item.after else {
            continue;
        };
        let version = planned
            .versions
            .get(&item.purchase_id)
            .copied()
            .ok_or_else(|| conflict("purchases"))?;
        let pending = after.pending();
        let updated = sqlx::query(
            "UPDATE finance.purchases
             SET competence = $4, competence_source = $5, competence_pending = $6,
                 competence_pending_reason = $7, competence_warnings = $8,
                 version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3",
        )
        .bind(item.purchase_id)
        .bind(company_id)
        .bind(version)
        .bind(after.month())
        .bind(after.source().as_str())
        .bind(pending.map(|pending| pending.month()))
        .bind(pending.map(|pending| pending.reason().as_str()))
        .bind(warnings_json(after.warnings()))
        .execute(&mut *conn)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(conflict("purchases"));
        }
    }
    let undone: Vec<Uuid> = moving
        .iter()
        .filter(|item| item.resolved.is_none())
        .map(|item| item.purchase_id)
        .collect();
    if !undone.is_empty() {
        let (reverted_purchases, reverted_taxes): (Vec<Uuid>, Vec<Uuid>) = moving
            .iter()
            .flat_map(|item| {
                item.reverted
                    .iter()
                    .map(move |tax_id| (item.purchase_id, *tax_id))
            })
            .unzip();
        sqlx::query(
            "UPDATE finance.purchase_withholdings
             SET status = CASE
                 WHEN (purchase_id, tax_id) IN (SELECT * FROM unnest($2::uuid[], $3::uuid[]))
                 THEN 'reverted' ELSE 'canceled' END
             WHERE purchase_id = ANY($1) AND status = 'withheld'",
        )
        .bind(&undone)
        .bind(&reverted_purchases)
        .bind(&reverted_taxes)
        .execute(&mut *conn)
        .await?;
        take_out_of_reverted(conn, &moving).await?;
        sqlx::query(
            "DELETE FROM finance.purchase_withholding_parts h
             USING finance.purchase_withholdings w
             WHERE h.purchase_id = ANY($1) AND w.purchase_id = h.purchase_id
               AND w.tax_id = h.tax_id AND w.status = 'canceled'",
        )
        .bind(&undone)
        .execute(&mut *conn)
        .await?;
    }
    let changes: Vec<MonthlyWithholdingChange> = per_item.values().flatten().cloned().collect();
    if changes.iter().any(|change| change.exit.is_some()) {
        refuse_closed_month(conn, company_id, first_of_month(planned.today)).await?;
    }
    apply_months(conn, &changes, audit.forced, planned.second_guide).await?;
    let mut actions: Vec<ActionPerformed> = Vec::new();
    for change in &changes {
        if let Some(exit) = &change.exit {
            let mut action = guide_reversal_action(
                &audit.caller,
                exit.guide_id,
                change.month.payee_id(),
                &exit.offset,
            );
            action.company_id = Some(company_id);
            action.assistant_connection_id = audit.assistant_connection_id;
            actions.push(action);
        }
    }
    for item in planned.plan.changed() {
        let months = per_item.get(&item.purchase_id).cloned().unwrap_or_default();
        let mut subjects: Vec<Uuid> = planned
            .producers
            .get(&item.purchase_id)
            .copied()
            .into_iter()
            .chain(months.iter().map(|change| change.month.payee_id()))
            .collect();
        subjects.sort();
        subjects.dedup();
        actions.extend(competence_action(
            audit,
            item,
            months_json(&months),
            subjects,
        ));
    }
    if !actions.is_empty() {
        enqueue(conn, &actions, &[]).await?;
    }
    if audit.trigger != CompetenceTrigger::Recompute {
        write_notices(conn, &move_notices(company_id, &moving, &taxes, audit)).await?;
    }
    Ok(true)
}

/// Enqueues `WithholdingCompetenceStale` for purchases this transaction could not resolve,
/// in batches of 500 (Delta 2 §2).
pub(super) async fn enqueue_stale(
    conn: &mut PgConnection,
    caller: &Caller,
    company_id: Uuid,
    purchase_ids: &[Uuid],
    cause: &str,
    replay: bool,
) -> Result<(), RepositoryError> {
    let mut ids = purchase_ids.to_vec();
    ids.sort();
    ids.dedup();
    let events: Vec<EventEnvelope> = ids
        .chunks(WithholdingCompetenceStale::MAX_PURCHASES)
        .map(|batch| {
            EventEnvelope::new(
                caller,
                &WithholdingCompetenceStale {
                    company_id,
                    purchase_ids: batch.to_vec(),
                    cause: cause.to_string(),
                    requested_by: caller.user_id(),
                    request_id: caller.request_id(),
                    replay,
                },
            )
        })
        .collect();
    if events.is_empty() {
        return Ok(());
    }
    enqueue(conn, &[], &events).await
}

/// A live trigger (documents write, the two subscribers): locks 4 to 6, plans, writes, and
/// sends what it could not resolve to `WithholdingCompetenceStale`. Locks 0 to 3 are the
/// caller's; lock 1 is already held (shared).
pub(super) struct Live {
    locked: Locked,
}

impl Live {
    pub(super) async fn lock(
        conn: &mut PgConnection,
        company_id: Uuid,
        purchase_ids: &[Uuid],
        incoming: &Incoming,
        extra_title_ids: &[Uuid],
    ) -> Result<Self, RepositoryError> {
        let candidates = candidate_months(conn, company_id, purchase_ids, incoming).await?;
        Ok(Self {
            locked: lock(
                conn,
                company_id,
                purchase_ids,
                &candidates,
                extra_title_ids,
                true,
            )
            .await?,
        })
    }

    pub(super) fn covers(&self, purchase_id: Uuid) -> bool {
        self.locked
            .purchases
            .iter()
            .any(|purchase| purchase.id == purchase_id)
    }

    pub(super) async fn finish(
        self,
        conn: &mut PgConnection,
        audit: &CompetenceAudit,
        mode: PlanMode,
        category_id: Option<Uuid>,
        late: &[Uuid],
        today: NaiveDate,
    ) -> Result<(), RepositoryError> {
        let company_id = self.locked.company_id;
        let planned = plan_locked(conn, &self.locked, mode, today).await?;
        let mut stale: Vec<Uuid> = planned.stale.clone();
        stale.extend(late.iter().copied().filter(|id| !self.covers(*id)));
        if !write(conn, company_id, &planned, audit, category_id).await? {
            stale.extend(self.locked.purchase_ids());
        }
        enqueue_stale(
            conn,
            &audit.caller,
            company_id,
            &stale,
            audit.trigger.as_str(),
            audit.replay,
        )
        .await
    }
}

pub struct PgCompetence {
    pool: PgPool,
    guide_reversal: bool,
    second_guide: bool,
}

impl PgCompetence {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            guide_reversal: GUIDE_REVERSAL_ACTIVE,
            second_guide: SECOND_GUIDE_ACTIVE,
        }
    }

    /// As the release that writes what leaves a guide as a reversal.
    #[cfg(test)]
    pub fn reversing_guides(mut self) -> Self {
        self.guide_reversal = true;
        self
    }

    /// As the release that opens another guide in a month whose guide has a payment.
    #[cfg(test)]
    pub fn opening_next_guides(mut self) -> Self {
        self.second_guide = true;
        self
    }
}

#[async_trait]
impl CompetenceReader for PgCompetence {
    async fn resolve(
        &self,
        company_id: Uuid,
        purchase_id: Uuid,
        today: NaiveDate,
    ) -> Result<Resolved, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        let purchased_on: NaiveDate = sqlx::query_scalar(
            "SELECT purchased_on FROM finance.purchases WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(purchase_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| conflict("purchases"))?;
        let (fiscal, documents) = sources(&mut conn, company_id, &[purchase_id])
            .await?
            .remove(&purchase_id)
            .unwrap_or_default();
        Ok(resolve(purchased_on, today, &fiscal, &documents))
    }
}

async fn scope_ids(
    conn: &mut PgConnection,
    company_id: Uuid,
    scope: &RecomputeScope,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT p.id FROM finance.purchases p
         WHERE p.company_id = $1
           AND ($2::date IS NULL OR p.purchased_on >= $2)
           AND ($3::date IS NULL OR p.purchased_on <= $3)
           AND (cardinality($4::uuid[]) = 0 OR p.id = ANY($4))
           AND EXISTS (SELECT 1 FROM finance.purchase_withholdings w WHERE w.purchase_id = p.id)
         ORDER BY p.id",
    )
    .bind(company_id)
    .bind(scope.from)
    .bind(scope.to)
    .bind(&scope.purchase_ids)
    .fetch_all(&mut *conn)
    .await?)
}

async fn scope_count(
    conn: &mut PgConnection,
    company_id: Uuid,
    scope: &RecomputeScope,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM finance.purchases p
         WHERE p.company_id = $1
           AND ($2::date IS NULL OR p.purchased_on >= $2)
           AND ($3::date IS NULL OR p.purchased_on <= $3)
           AND (cardinality($4::uuid[]) = 0 OR p.id = ANY($4))
           AND EXISTS (SELECT 1 FROM finance.purchase_withholdings w WHERE w.purchase_id = p.id)",
    )
    .bind(company_id)
    .bind(scope.from)
    .bind(scope.to)
    .bind(&scope.purchase_ids)
    .fetch_one(&mut *conn)
    .await?)
}

async fn all_named_exist(
    conn: &mut PgConnection,
    company_id: Uuid,
    scope: &RecomputeScope,
) -> Result<bool, RepositoryError> {
    if scope.purchase_ids.is_empty() {
        return Ok(true);
    }
    let found: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.purchases WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(&scope.purchase_ids)
    .fetch_one(&mut *conn)
    .await?;
    Ok(found == scope.purchase_ids.len() as i64)
}

/// The route's candidate months: every month the scope resolves to, read before the locks.
async fn resolved_months(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
    today: NaiveDate,
) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
    let purchases = load_purchases(conn, company_id, ids, false).await?;
    let mut found = sources(conn, company_id, ids).await?;
    Ok(purchases
        .iter()
        .filter_map(|purchase| {
            let (fiscal, documents) = found.remove(&purchase.id).unwrap_or_default();
            resolve(purchase.purchased_on, today, &fiscal, &documents)
                .resolution()
                .map(|resolution| resolution.month)
        })
        .collect())
}

enum Scoped {
    Ids(Vec<Uuid>),
    Refused(Recomputed),
}

async fn scoped(conn: &mut PgConnection, request: &PlanRequest) -> Result<Scoped, RepositoryError> {
    if !all_named_exist(conn, request.company_id, &request.scope).await? {
        return Ok(Scoped::Refused(Recomputed::NotFound));
    }
    let count = scope_count(conn, request.company_id, &request.scope).await?;
    if count > MAX_SCOPE {
        return Ok(Scoped::Refused(Recomputed::TooLarge(count)));
    }
    Ok(Scoped::Ids(
        scope_ids(conn, request.company_id, &request.scope).await?,
    ))
}

fn mode_of(request: &PlanRequest) -> PlanMode {
    PlanMode::Recompute {
        force: request.force,
    }
}

#[async_trait]
impl CompetenceMover for PgCompetence {
    async fn dry_run(&self, request: &PlanRequest) -> Result<Recomputed, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await?;
        sqlx::query("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await?;
        let ids = match scoped(&mut tx, request).await? {
            Scoped::Ids(ids) => ids,
            Scoped::Refused(refused) => return Ok(refused),
        };
        let candidates = resolved_months(&mut tx, request.company_id, &ids, request.today).await?;
        let mut locked = lock(&mut tx, request.company_id, &ids, &candidates, &[], false).await?;
        locked.guide_reversal = self.guide_reversal;
        locked.second_guide = self.second_guide;
        let planned = plan_locked(&mut tx, &locked, mode_of(request), request.today).await?;
        tx.rollback().await?;
        Ok(Recomputed::Planned(Planned {
            digest: plan_digest(request, &planned.plan),
            plan: planned.plan,
            ignored: planned.ignored,
        }))
    }

    async fn apply(&self, request: &ApplyRequest) -> Result<Recomputed, RepositoryError> {
        let plan_request = &request.plan;
        let company_id = plan_request.company_id;
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await?;
        lock_exclusive(&mut tx, company_id).await?;
        let ids = match scoped(&mut tx, plan_request).await? {
            Scoped::Ids(ids) => ids,
            Scoped::Refused(refused) => return Ok(refused),
        };
        let candidates = resolved_months(&mut tx, company_id, &ids, plan_request.today).await?;
        let mut locked = lock(&mut tx, company_id, &ids, &candidates, &[], true).await?;
        locked.guide_reversal = self.guide_reversal;
        locked.second_guide = self.second_guide;
        let planned =
            plan_locked(&mut tx, &locked, mode_of(plan_request), plan_request.today).await?;
        let digest = plan_digest(plan_request, &planned.plan);
        if digest != request.plan_digest || !planned.stale.is_empty() {
            return Ok(Recomputed::PlanChanged);
        }
        let audit = CompetenceAudit {
            caller: request.actor.caller().clone(),
            company_id,
            assistant_connection_id: request.actor.caller().assistant_connection_id(),
            trigger: CompetenceTrigger::Recompute,
            run_id: Some(request.run_id),
            forced: plan_request.force,
            replay: false,
            requested_by: None,
        };
        if !write(
            &mut tx,
            company_id,
            &planned,
            &audit,
            Some(request.category_id),
        )
        .await?
        {
            return Err(conflict("categories"));
        }
        let run = crate::application::usecases::withholding_competence::recompute::run_action(
            &request.actor,
            request,
            &planned.plan,
        );
        enqueue(&mut tx, &[run], &[]).await?;
        tx.commit().await?;
        Ok(Recomputed::Planned(Planned {
            digest,
            plan: planned.plan,
            ignored: planned.ignored,
        }))
    }

    async fn refresh(&self, request: &RefreshRequest) -> Result<Refreshed, RepositoryError> {
        let company_id = request.actor.company_id();
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *tx)
            .await?;
        if !try_lock_shared(&mut tx, company_id).await? {
            return Ok(Refreshed::Busy);
        }
        let mut live = Live::lock(
            &mut tx,
            company_id,
            &request.purchase_ids,
            &Incoming::default(),
            &[],
        )
        .await?;
        live.locked.guide_reversal = self.guide_reversal;
        live.locked.second_guide = self.second_guide;
        let audit = CompetenceAudit {
            caller: request.actor.caller().clone(),
            company_id,
            assistant_connection_id: None,
            trigger: if request.replay {
                CompetenceTrigger::FiscalNote
            } else {
                CompetenceTrigger::Document
            },
            run_id: None,
            forced: false,
            replay: request.replay,
            requested_by: request.requested_by,
        };
        let mode = if request.replay {
            PlanMode::Replay
        } else {
            PlanMode::Live
        };
        live.finish(
            &mut tx,
            &audit,
            mode,
            Some(request.category_id),
            &[],
            request.today,
        )
        .await?;
        tx.commit().await?;
        Ok(Refreshed::Done)
    }
}
