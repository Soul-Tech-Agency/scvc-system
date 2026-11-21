use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::writes::{check_transactions, insert_transaction, share_account};
use super::{corrupt, stale};
use crate::application::repositories::{
    Outcome, Refusal, TransactionFilter, TransactionRepository,
};
use crate::enterprise::entities::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::{CashDirection, TransactionOrigin};

#[derive(FromRow)]
pub(crate) struct TransactionRow {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    direction: String,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    origin: String,
    origin_id: Option<Uuid>,
    category_id: Option<Uuid>,
    title_category_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl TransactionRow {
    pub(crate) fn into_transaction(self) -> Result<Transaction, RepositoryError> {
        Transaction::restore(
            self.id,
            self.company_id,
            TransactionDraft {
                account_id: self.account_id,
                direction: CashDirection::parse(&self.direction).map_err(corrupt)?,
                amount: self.amount,
                occurred_on: self.occurred_on,
                description: self.description,
                origin: TransactionOrigin::restore(&self.origin, self.origin_id, self.category_id)
                    .map_err(corrupt)?,
            },
            self.created_at,
            self.deleted_at,
        )
        .map(|transaction| transaction.with_title_category(self.title_category_id))
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, account_id, direction, amount, occurred_on, description, origin, origin_id, category_id,
       (SELECT ti.category_id FROM finance.settlements s JOIN finance.titles ti ON ti.id = s.title_id
        WHERE tr.origin = 'settlement' AND s.company_id = tr.company_id AND s.id = tr.origin_id) AS title_category_id,
       created_at, deleted_at
FROM finance.transactions tr"
    };
}

const FIND: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
);

const FIND_BY_ORIGIN: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND origin = $2 AND origin_id = $3 AND deleted_at IS NULL ORDER BY id"
);

macro_rules! filter {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
  AND ($2::UUID IS NULL OR account_id = $2)
  AND ($3::DATE IS NULL OR occurred_on >= $3)
  AND ($4::DATE IS NULL OR occurred_on <= $4)
  AND ($5::TEXT IS NULL OR direction = $5)
  AND ($6::UUID IS NULL OR category_id = $6 OR (origin = 'settlement' AND EXISTS (
       SELECT 1 FROM finance.settlements s JOIN finance.titles ti ON ti.id = s.title_id
       WHERE s.company_id = tr.company_id AND s.id = tr.origin_id AND ti.category_id = $6)))"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY occurred_on DESC, created_at DESC, id DESC LIMIT $7 OFFSET $8"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.transactions tr", filter!());

const REMOVE: &str = "
UPDATE finance.transactions SET deleted_at = $3
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL";

pub(crate) struct PgTransactionRepository {
    pool: PgPool,
}

impl PgTransactionRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TransactionRepository for PgTransactionRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        sqlx::query_as::<_, TransactionRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(TransactionRow::into_transaction)
            .transpose()
    }

    async fn find_by_origin(
        &self,
        company_id: Uuid,
        origin: TransactionOrigin,
    ) -> Result<Vec<Transaction>, RepositoryError> {
        sqlx::query_as::<_, TransactionRow>(FIND_BY_ORIGIN)
            .bind(company_id)
            .bind(origin.as_str())
            .bind(origin.origin_id())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(TransactionRow::into_transaction)
            .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<Transaction>, RepositoryError> {
        let direction = filter.direction.map(|d| d.as_str());
        let rows = sqlx::query_as::<_, TransactionRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.account_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(direction)
            .bind(filter.category_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.account_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(direction)
            .bind(filter.category_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(TransactionRow::into_transaction)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let refs: Vec<&Transaction> = transactions.iter().collect();
        if let Some(refusal) = check_transactions(&mut tx, &refs).await? {
            return Ok(Outcome::Refused(refusal));
        }
        for transaction in transactions {
            insert_transaction(&mut tx, transaction).await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        transactions: &[Transaction],
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let mut accounts: Vec<(Uuid, Uuid)> = transactions
            .iter()
            .map(|t| (t.account_id(), t.company_id()))
            .collect();
        accounts.sort();
        accounts.dedup();
        for (account_id, company_id) in accounts {
            if share_account(&mut tx, company_id, account_id)
                .await?
                .is_none()
            {
                return Ok(Outcome::Refused(Refusal::AccountNotFound));
            }
        }
        for transaction in transactions {
            let removed = sqlx::query(REMOVE)
                .bind(transaction.company_id())
                .bind(transaction.id())
                .bind(transaction.deleted_at())
                .execute(&mut *tx)
                .await?;
            if removed.rows_affected() == 0 {
                return Err(stale("transactions_removed"));
            }
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
