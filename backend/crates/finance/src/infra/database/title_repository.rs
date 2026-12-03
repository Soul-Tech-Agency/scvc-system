use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Days, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::writes::write_title;
use super::{corrupt, stale};
use crate::application::repositories::{
    DueBuckets, DueTotals, Outcome, TitleChange, TitleFilter, TitleRepository, TitleTotals,
};
use crate::enterprise::entities::{Installment, Title};
use crate::enterprise::value_objects::{TitleKind, TitleOrigin};

#[derive(FromRow)]
struct TitleRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    partner_id: Uuid,
    description: String,
    category_id: Uuid,
    origin: String,
    origin_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct InstallmentRow {
    title_id: Uuid,
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, kind, partner_id, description, category_id, origin, origin_id, version, created_at, deleted_at FROM finance.titles t"
    };
}

const FIND: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND id = $2 AND ($3 OR deleted_at IS NULL)"
);

const FIND_BY_ORIGIN: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND origin = $2 AND origin_id = $3 AND deleted_at IS NULL"
);

macro_rules! filter {
    () => {
        " WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND ($2::TEXT IS NULL OR t.kind = $2)
  AND ($3::UUID IS NULL OR t.partner_id = $3)
  AND ($4::UUID IS NULL OR t.category_id = $4)
  AND ($5::TEXT IS NULL
       OR ($5 = 'open' AND t.next_due_on IS NOT NULL)
       OR ($5 = 'overdue' AND t.next_due_on < $6)
       OR ($5 = 'settled' AND t.next_due_on IS NULL))
  AND (($7::DATE IS NULL AND $8::DATE IS NULL) OR EXISTS (
       SELECT 1 FROM finance.installments i
       WHERE i.title_id = t.id
         AND ($7::DATE IS NULL OR i.due_on >= $7)
         AND ($8::DATE IS NULL OR i.due_on <= $8)))
  AND ($9::TEXT IS NULL OR t.origin = $9)
  AND ($10::UUID IS NULL OR t.origin_id = $10)
  AND ($11::UUID[] IS NULL OR t.id = ANY($11))"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY t.next_due_on ASC NULLS LAST, t.id LIMIT $12 OFFSET $13"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.titles t", filter!());

const TOTALS: &str = "
SELECT t.kind,
  count(*) FILTER (WHERE i.due_on < $2)::BIGINT AS overdue_count,
  coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on < $2), 0)::BIGINT AS overdue_amount,
  count(*) FILTER (WHERE i.due_on = $2)::BIGINT AS due_today_count,
  coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on = $2), 0)::BIGINT AS due_today_amount,
  count(*) FILTER (WHERE i.due_on > $2)::BIGINT AS next_7_days_count,
  coalesce(sum(i.amount - i.settled) FILTER (WHERE i.due_on > $2), 0)::BIGINT AS next_7_days_amount
FROM finance.titles t
JOIN finance.installments i ON i.company_id = t.company_id AND i.title_id = t.id
WHERE t.company_id = $1 AND t.deleted_at IS NULL
  AND t.next_due_on IS NOT NULL AND t.next_due_on <= $3
  AND i.settled < i.amount AND i.due_on <= $3
GROUP BY t.kind";

#[derive(FromRow)]
struct TotalsRow {
    kind: String,
    overdue_count: i64,
    overdue_amount: i64,
    due_today_count: i64,
    due_today_amount: i64,
    next_7_days_count: i64,
    next_7_days_amount: i64,
}

const INSTALLMENTS: &str = "
SELECT title_id, number, due_on, amount, settled FROM finance.installments
WHERE title_id = ANY($1) ORDER BY title_id, number";

const LOCK_VERSION: &str = "
SELECT id FROM finance.titles WHERE company_id = $1 AND id = $2 AND version = $3 FOR UPDATE";

const DELETE_SETTLEMENT_TRANSACTIONS: &str = "
DELETE FROM finance.transactions
WHERE company_id = $1 AND origin = 'settlement'
  AND origin_id IN (SELECT id FROM finance.settlements WHERE company_id = $1 AND title_id = $2)";

const SHARE_SETTLEMENT_ACCOUNTS: &str = "
SELECT a.id FROM finance.accounts a
WHERE a.company_id = $1
  AND a.id IN (
    SELECT t.account_id FROM finance.transactions t
    WHERE t.company_id = $1 AND t.origin = 'settlement'
      AND t.origin_id IN (SELECT s.id FROM finance.settlements s WHERE s.company_id = $1 AND s.title_id = $2)
  )
ORDER BY a.id
FOR SHARE OF a";

const DELETE: &str = "DELETE FROM finance.titles WHERE company_id = $1 AND id = $2";

async fn load_titles(
    conn: &mut PgConnection,
    rows: Vec<TitleRow>,
) -> Result<Vec<Title>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let mut installments: HashMap<Uuid, Vec<Installment>> = HashMap::new();
    for row in sqlx::query_as::<_, InstallmentRow>(INSTALLMENTS)
        .persistent(false)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
    {
        installments.entry(row.title_id).or_default().push(
            Installment::restore(row.number, row.due_on, row.amount, row.settled)
                .map_err(corrupt)?,
        );
    }
    rows.into_iter()
        .map(|row| {
            Title::restore(
                row.id,
                row.company_id,
                TitleKind::parse(&row.kind).map_err(corrupt)?,
                row.partner_id,
                &row.description,
                row.category_id,
                TitleOrigin::restore(&row.origin, row.origin_id).map_err(corrupt)?,
                installments.remove(&row.id).unwrap_or_default(),
                row.version,
                row.created_at,
                row.deleted_at,
            )
            .map_err(corrupt)
        })
        .collect()
}

pub(crate) struct PgTitleRepository {
    pool: PgPool,
}

impl PgTitleRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn one(&self, row: Option<TitleRow>) -> Result<Option<Title>, RepositoryError> {
        let Some(row) = row else {
            return Ok(None);
        };
        let mut conn = self.pool.acquire().await?;
        Ok(load_titles(&mut conn, vec![row]).await?.pop())
    }

    async fn find_with(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<Title>, RepositoryError> {
        let row = sqlx::query_as::<_, TitleRow>(FIND)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
            .fetch_optional(&self.pool)
            .await?;
        self.one(row).await
    }
}

#[async_trait]
impl TitleRepository for PgTitleRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Title>, RepositoryError> {
        self.find_with(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Title>, RepositoryError> {
        self.find_with(company_id, id, true).await
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TitleOrigin,
    ) -> Result<Option<Title>, RepositoryError> {
        let row = sqlx::query_as::<_, TitleRow>(FIND_BY_ORIGIN)
            .bind(company_id)
            .bind(origin.as_str())
            .bind(origin.origin_id())
            .fetch_optional(&self.pool)
            .await?;
        self.one(row).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TitleFilter,
        today: NaiveDate,
        page: &PageRequest,
    ) -> Result<Page<Title>, RepositoryError> {
        let kind = filter.kind.map(|k| k.as_str());
        let status = filter.status.map(|s| s.as_str());
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query_as::<_, TitleRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(kind)
            .bind(filter.partner_id)
            .bind(filter.category_id)
            .bind(status)
            .bind(today)
            .bind(filter.due_from)
            .bind(filter.due_to)
            .bind(filter.origin)
            .bind(filter.origin_id)
            .bind(filter.ids.as_deref())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(kind)
            .bind(filter.partner_id)
            .bind(filter.category_id)
            .bind(status)
            .bind(today)
            .bind(filter.due_from)
            .bind(filter.due_to)
            .bind(filter.origin)
            .bind(filter.origin_id)
            .bind(filter.ids.as_deref())
            .fetch_one(&mut *conn)
            .await?;
        let items = load_titles(&mut conn, rows).await?;
        Ok(Page { items, total })
    }

    async fn totals(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<TitleTotals, RepositoryError> {
        let limit = today.checked_add_days(Days::new(7)).unwrap_or(today);
        let rows = sqlx::query_as::<_, TotalsRow>(TOTALS)
            .persistent(false)
            .bind(company_id)
            .bind(today)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        let mut totals = TitleTotals::default();
        for row in rows {
            let buckets = DueBuckets {
                overdue: DueTotals {
                    count: row.overdue_count,
                    amount: row.overdue_amount,
                },
                due_today: DueTotals {
                    count: row.due_today_count,
                    amount: row.due_today_amount,
                },
                next_7_days: DueTotals {
                    count: row.next_7_days_count,
                    amount: row.next_7_days_amount,
                },
            };
            match TitleKind::parse(&row.kind).map_err(corrupt)? {
                TitleKind::Payable => totals.payable = buckets,
                TitleKind::Receivable => totals.receivable = buckets,
            }
        }
        Ok(totals)
    }

    async fn save(
        &self,
        change: &TitleChange,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = write_title(&mut tx, change).await? {
            return Ok(Outcome::Refused(refusal));
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query_scalar::<_, Uuid>(SHARE_SETTLEMENT_ACCOUNTS)
            .bind(title.company_id())
            .bind(title.id())
            .fetch_all(&mut *tx)
            .await?;
        let locked: Option<Uuid> = sqlx::query_scalar(LOCK_VERSION)
            .bind(title.company_id())
            .bind(title.id())
            .bind(title.version())
            .fetch_optional(&mut *tx)
            .await?;
        if locked.is_none() {
            return Err(stale("titles_version"));
        }
        sqlx::query(DELETE_SETTLEMENT_TRANSACTIONS)
            .bind(title.company_id())
            .bind(title.id())
            .execute(&mut *tx)
            .await?;
        sqlx::query(DELETE)
            .bind(title.company_id())
            .bind(title.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
