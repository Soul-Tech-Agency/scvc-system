use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::company_withdrawal_repository::{
    CompanyWithdrawalFilter, CompanyWithdrawalGroup, CompanyWithdrawalRepository,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::company_withdrawal::{CompanyWithdrawal, WithdrawalAnswer};
use crate::enterprise::entities::offset::FORGOTTEN_REASON;

macro_rules! select_withdrawals {
    () => {
        "SELECT w.id, w.company_id, w.movement_id, w.ticket_id, w.product_id, w.harvest_id,
                w.quantity, w.withdrawn_on, w.occurred_at, w.status, w.purpose, w.reason,
                w.recipient_id, w.answered_by, w.answered_at, w.version, w.created_at
         FROM finance.company_withdrawals w"
    };
}

macro_rules! filter_withdrawals {
    () => {
        " WHERE w.company_id = $1
            AND ($2::uuid IS NULL OR w.product_id = $2)
            AND ($3::uuid IS NULL OR w.harvest_id = $3)
            AND ($4::text IS NULL OR w.status = $4)
            AND ($5::date IS NULL OR w.withdrawn_on >= $5)
            AND ($6::date IS NULL OR w.withdrawn_on <= $6)
            AND ($7::uuid IS NULL OR w.ticket_id = $7)
            AND ($8::uuid IS NULL OR w.movement_id = $8)"
    };
}

macro_rules! bind_filter {
    ($query:expr, $company_id:expr, $filter:expr) => {
        $query
            .bind($company_id)
            .bind($filter.product_id)
            .bind($filter.harvest_id)
            .bind($filter.status.map(|status| status.as_str()))
            .bind($filter.period.from())
            .bind($filter.period.to())
            .bind($filter.ticket_id)
            .bind($filter.movement_id)
    };
}

/// The average is that of the harvest position (the priced items of the purchases that stand), with
/// both divisions rounded half up, as `money::round_div` does.
const GROUPS: &str = concat!(
    "WITH taken AS (
       SELECT w.product_id, w.harvest_id, w.quantity,
              ($4::text IS NOT NULL OR w.status NOT IN ('sold', 'undone')) AS counts
       FROM finance.company_withdrawals w",
    filter_withdrawals!(),
    "), prices AS (
       SELECT p.product_id, p.harvest_id,
              div(sum(i.value) * 120000 + sum(i.quantity), sum(i.quantity) * 2) AS average_price
       FROM finance.purchases p
       JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1
       WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')
         AND i.value IS NOT NULL AND p.product_id IN (SELECT product_id FROM taken)
       GROUP BY p.product_id, p.harvest_id
     )
     SELECT t.product_id, t.harvest_id, p.average_price::bigint AS average_price,
            COALESCE(sum(t.quantity) FILTER (WHERE t.counts), 0)::bigint AS quantity,
            (sum(div(t.quantity * p.average_price + 30000, 60000))
               FILTER (WHERE t.counts))::bigint AS cost
     FROM taken t
     LEFT JOIN prices p
       ON p.product_id = t.product_id AND p.harvest_id IS NOT DISTINCT FROM t.harvest_id
     GROUP BY t.product_id, t.harvest_id, p.average_price
     ORDER BY t.product_id, t.harvest_id"
);

#[derive(sqlx::FromRow)]
struct CompanyWithdrawalRow {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    quantity: i64,
    withdrawn_on: NaiveDate,
    occurred_at: DateTime<Utc>,
    status: String,
    purpose: Option<String>,
    reason: Option<String>,
    recipient_id: Option<Uuid>,
    answered_by: Option<Uuid>,
    answered_at: Option<DateTime<Utc>>,
    version: i64,
    created_at: DateTime<Utc>,
}

impl TryFrom<CompanyWithdrawalRow> for CompanyWithdrawal {
    type Error = RepositoryError;

    fn try_from(row: CompanyWithdrawalRow) -> Result<Self, Self::Error> {
        let answer = match (row.purpose, row.reason, row.answered_at) {
            (Some(purpose), Some(reason), Some(answered_at)) => Some(WithdrawalAnswer {
                purpose: purpose.parse().map_err(corrupt)?,
                reason,
                recipient_id: row.recipient_id,
                answered_by: row.answered_by,
                answered_at,
            }),
            _ => None,
        };
        Ok(Self {
            id: row.id,
            company_id: row.company_id,
            movement_id: row.movement_id,
            ticket_id: row.ticket_id,
            product_id: row.product_id,
            harvest_id: row.harvest_id,
            quantity: row.quantity,
            withdrawn_on: row.withdrawn_on,
            occurred_at: row.occurred_at,
            status: row.status.parse().map_err(corrupt)?,
            answer,
            version: row.version,
            created_at: row.created_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct GroupRow {
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    average_price: Option<i64>,
    quantity: i64,
    cost: Option<i64>,
}

pub struct PgCompanyWithdrawalRepository {
    pool: PgPool,
}

impl PgCompanyWithdrawalRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn one(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError> {
        sqlx::query_as::<_, CompanyWithdrawalRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(CompanyWithdrawal::try_from)
            .transpose()
    }
}

#[async_trait]
impl CompanyWithdrawalRepository for PgCompanyWithdrawalRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError> {
        self.one(
            concat!(
                select_withdrawals!(),
                " WHERE w.company_id = $1 AND w.id = $2"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError> {
        self.one(
            concat!(
                select_withdrawals!(),
                " WHERE w.company_id = $1 AND w.movement_id = $2"
            ),
            company_id,
            movement_id,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<CompanyWithdrawal>, RepositoryError> {
        let query = sqlx::query_as::<_, CompanyWithdrawalRow>(concat!(
            select_withdrawals!(),
            filter_withdrawals!(),
            " ORDER BY w.withdrawn_on DESC, w.created_at DESC, w.id DESC LIMIT $9 OFFSET $10"
        ));
        let items = bind_filter!(query, company_id, filter)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(CompanyWithdrawal::try_from)
            .collect::<Result<_, _>>()?;
        let query = sqlx::query_scalar::<_, i64>(concat!(
            "SELECT count(*) FROM finance.company_withdrawals w",
            filter_withdrawals!()
        ));
        let total = bind_filter!(query, company_id, filter)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page { items, total })
    }

    async fn groups(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
    ) -> Result<Vec<CompanyWithdrawalGroup>, RepositoryError> {
        let query = sqlx::query_as::<_, GroupRow>(GROUPS);
        Ok(bind_filter!(query, company_id, filter)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|row| CompanyWithdrawalGroup {
                product_id: row.product_id,
                harvest_id: row.harvest_id,
                average_price: row.average_price,
                quantity: row.quantity,
                cost: row.cost,
            })
            .collect())
    }
}

pub(super) async fn write(
    conn: &mut PgConnection,
    change: &Stored<CompanyWithdrawal>,
) -> Result<(), RepositoryError> {
    let row = change.entity();
    let answer = row.answer.as_ref();
    let query = match change {
        Stored::New(_) => sqlx::query(
            "INSERT INTO finance.company_withdrawals
               (id, company_id, version, status, purpose, reason, recipient_id, answered_by,
                answered_at, movement_id, ticket_id, product_id, harvest_id, quantity,
                withdrawn_on, occurred_at, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
        ),
        Stored::Changed(_) => sqlx::query(
            "UPDATE finance.company_withdrawals
             SET status = $4, purpose = $5, reason = $6, recipient_id = $7, answered_by = $8,
                 answered_at = $9, version = version + 1
             WHERE id = $1 AND company_id = $2 AND version = $3",
        ),
    }
    .bind(row.id)
    .bind(row.company_id)
    .bind(row.version)
    .bind(row.status.as_str())
    .bind(answer.map(|answer| answer.purpose.as_str()))
    .bind(answer.map(|answer| answer.reason.as_str()))
    .bind(answer.and_then(|answer| answer.recipient_id))
    .bind(answer.and_then(|answer| answer.answered_by))
    .bind(answer.map(|answer| answer.answered_at));
    let query = match change {
        Stored::New(_) => query
            .bind(row.movement_id)
            .bind(row.ticket_id)
            .bind(row.product_id)
            .bind(row.harvest_id)
            .bind(row.quantity)
            .bind(row.withdrawn_on)
            .bind(row.occurred_at)
            .bind(row.created_at),
        Stored::Changed(_) => query,
    };
    if query.execute(conn).await?.rows_affected() == 1 {
        Ok(())
    } else {
        Err(conflict("company_withdrawals"))
    }
}

/// The new version refuses a correction that started from the old text.
pub(super) async fn forget_reasons(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE finance.company_withdrawals SET reason = $3, version = version + 1
         WHERE company_id = $1 AND recipient_id = $2",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}
