use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::writes::{
    check_transactions, insert_settlement, insert_transaction, share_account, write_title,
};
use super::{corrupt, stale};
use crate::application::repositories::{
    Outcome, Refusal, SettlementFilter, SettlementRepository, TitleChange,
};
use crate::enterprise::entities::{Settlement, Title, Transaction};
use crate::enterprise::value_objects::TitleKind;

#[derive(FromRow)]
struct SettlementRow {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    title_kind: String,
    installment_number: i16,
    account_id: Uuid,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl SettlementRow {
    fn into_settlement(self) -> Result<Settlement, RepositoryError> {
        Settlement::restore(
            self.id,
            self.company_id,
            self.title_id,
            TitleKind::parse(&self.title_kind)
                .map_err(corrupt)?
                .cash_direction(),
            self.installment_number,
            self.account_id,
            [self.amount, self.interest, self.discount],
            self.settled_on,
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)
    }
}

macro_rules! columns {
    () => {
        "SELECT id, company_id, title_id, (SELECT t.kind FROM finance.titles t WHERE t.id = s.title_id) AS title_kind, installment_number, account_id, amount, interest, discount, settled_on, created_at, deleted_at FROM finance.settlements s"
    };
}

const FIND: &str = concat!(
    columns!(),
    " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
);

macro_rules! filter {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
  AND ($2::UUID IS NULL OR title_id = $2)
  AND ($3::UUID IS NULL OR account_id = $3)
  AND ($4::DATE IS NULL OR settled_on >= $4)
  AND ($5::DATE IS NULL OR settled_on <= $5)"
    };
}

const LIST: &str = concat!(
    columns!(),
    filter!(),
    " ORDER BY settled_on DESC, id DESC LIMIT $6 OFFSET $7"
);

const COUNT: &str = concat!("SELECT count(*) FROM finance.settlements", filter!());

const REMOVE: &str = "
UPDATE finance.settlements SET deleted_at = $3
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL";

const REMOVE_TRANSACTION: &str = "
UPDATE finance.transactions SET deleted_at = $3
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL";

pub(crate) struct PgSettlementRepository {
    pool: PgPool,
}

impl PgSettlementRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettlementRepository for PgSettlementRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(FIND)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(SettlementRow::into_settlement)
            .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &SettlementFilter,
        page: &PageRequest,
    ) -> Result<Page<Settlement>, RepositoryError> {
        let rows = sqlx::query_as::<_, SettlementRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(filter.title_id)
            .bind(filter.account_id)
            .bind(filter.from)
            .bind(filter.to)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .persistent(false)
            .bind(company_id)
            .bind(filter.title_id)
            .bind(filter.account_id)
            .bind(filter.from)
            .bind(filter.to)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(SettlementRow::into_settlement)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        settlement: &Settlement,
        transaction: &Transaction,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if let Some(refusal) = check_transactions(&mut tx, &[transaction]).await? {
            return Ok(Outcome::Refused(refusal));
        }
        if let Some(refusal) = write_title(&mut tx, &TitleChange::Update(title.clone())).await? {
            return Ok(Outcome::Refused(refusal));
        }
        insert_settlement(&mut tx, settlement).await?;
        insert_transaction(&mut tx, transaction).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        settlement: &Settlement,
        transaction: Option<&Transaction>,
        title: &Title,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if share_account(&mut tx, settlement.company_id(), settlement.account_id())
            .await?
            .is_none()
        {
            return Ok(Outcome::Refused(Refusal::AccountNotFound));
        }
        if let Some(refusal) = write_title(&mut tx, &TitleChange::Update(title.clone())).await? {
            return Ok(Outcome::Refused(refusal));
        }
        let removed = sqlx::query(REMOVE)
            .bind(settlement.company_id())
            .bind(settlement.id())
            .bind(settlement.deleted_at())
            .execute(&mut *tx)
            .await?;
        if removed.rows_affected() == 0 {
            return Err(stale("settlements_removed"));
        }
        if let Some(transaction) = transaction {
            sqlx::query(REMOVE_TRANSACTION)
                .bind(transaction.company_id())
                .bind(transaction.id())
                .bind(transaction.deleted_at())
                .execute(&mut *tx)
                .await?;
        }
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
