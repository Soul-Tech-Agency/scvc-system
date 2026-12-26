use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::dashboard_queries::{find_account_balance_total, find_title_totals};
use crate::application::repositories::traits::card_account_reader::{
    CardAccount, CardAccountReader, CardAccounts, CardMovement,
};
use crate::enterprise::entities::card_conversion::Reading;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const CARD_ACCOUNTS: &str = "WITH cards AS (
       SELECT a.id, a.name, a.opening_on, a.opening_balance, c.last_closed,
              GREATEST(a.opening_on, (c.last_closed + interval '1 month')::date) AS starts_on
       FROM finance.accounts a
       LEFT JOIN LATERAL (
         SELECT max(p.month) AS last_closed FROM finance.account_period_closes p
         WHERE p.company_id = a.company_id AND p.account_id = a.id AND p.reopened_at IS NULL
       ) c ON true
       WHERE a.company_id = $1 AND a.kind = 'card' AND a.deleted_at IS NULL
         AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)
     )
     SELECT c.id, c.name, c.opening_on, c.last_closed, c.starts_on,
            (c.opening_balance + COALESCE(m.before, 0))::bigint,
            (c.opening_balance + COALESCE(m.total, 0))::bigint
     FROM cards c
     LEFT JOIN LATERAL (
       SELECT SUM(x.signed) AS total,
              SUM(x.signed) FILTER (WHERE x.occurred_on < c.starts_on) AS before
       FROM (SELECT t.occurred_on,
                    CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END AS signed
             FROM finance.transactions t
             WHERE t.account_id = c.id AND t.deleted_at IS NULL) x
     ) m ON true
     ORDER BY c.name, c.id";

const MOVEMENTS: &str =
    "SELECT t.account_id, t.id, t.occurred_on, t.direction, t.amount, t.description,
            t.origin, t.origin_id, t.category_id, side.kind AS other_side
     FROM unnest($2::uuid[], $3::date[]) s (account_id, starts_on)
     JOIN finance.transactions t ON t.account_id = s.account_id AND t.occurred_on >= s.starts_on
     LEFT JOIN finance.transactions o
       ON t.origin = 'transfer' AND o.origin = 'transfer' AND o.origin_id = t.origin_id
      AND o.id <> t.id AND o.deleted_at IS NULL AND o.company_id = t.company_id
     LEFT JOIN finance.accounts side
       ON side.id = o.account_id AND side.company_id = t.company_id
     WHERE t.company_id = $1 AND t.deleted_at IS NULL
     ORDER BY t.occurred_on, t.created_at, t.id";

type CardAccountRow = (
    Uuid,
    String,
    NaiveDate,
    Option<NaiveDate>,
    NaiveDate,
    i64,
    i64,
);

#[derive(sqlx::FromRow)]
struct MovementRow {
    account_id: Uuid,
    id: Uuid,
    occurred_on: NaiveDate,
    direction: String,
    amount: i64,
    description: String,
    origin: String,
    origin_id: Option<Uuid>,
    category_id: Option<Uuid>,
    other_side: Option<String>,
}

impl MovementRow {
    fn into_movement(self) -> Result<(Uuid, CardMovement), RepositoryError> {
        let direction = self.direction.parse().map_err(corrupt)?;
        let origin = TransactionOrigin::new(&self.origin, self.origin_id, self.category_id)
            .map_err(corrupt)?;
        let other_side = self
            .other_side
            .map(|kind| kind.parse::<AccountKind>())
            .transpose()
            .map_err(corrupt)?;
        Ok((
            self.account_id,
            CardMovement {
                transaction_id: self.id,
                occurred_on: self.occurred_on,
                direction,
                amount: self.amount,
                description: self.description,
                reading: Reading::of(origin, direction, other_side),
            },
        ))
    }
}

pub struct PgCardAccountReader {
    pool: PgPool,
}

impl PgCardAccountReader {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CardAccountReader for PgCardAccountReader {
    async fn read(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<CardAccounts, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let accounts_balance = find_account_balance_total(&mut tx, company_id, None)
            .await?
            .unwrap_or_default();
        let open_payables = find_title_totals(&mut tx, company_id, None, today)
            .await?
            .payable
            .open_amount;
        let kinds: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, kind FROM finance.accounts WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_all(&mut *tx)
        .await?;
        let rows: Vec<CardAccountRow> = sqlx::query_as(CARD_ACCOUNTS)
            .bind(company_id)
            .fetch_all(&mut *tx)
            .await?;
        let (ids, starts): (Vec<Uuid>, Vec<NaiveDate>) =
            rows.iter().map(|row| (row.0, row.4)).unzip();
        let moved: Vec<MovementRow> = sqlx::query_as(MOVEMENTS)
            .bind(company_id)
            .bind(&ids)
            .bind(&starts)
            .fetch_all(&mut *tx)
            .await?;
        tx.commit().await?;

        let mut movements: HashMap<Uuid, Vec<CardMovement>> = HashMap::new();
        for row in moved {
            let (account_id, movement) = row.into_movement()?;
            movements.entry(account_id).or_default().push(movement);
        }
        Ok(CardAccounts {
            accounts_balance,
            open_payables,
            kinds: kinds
                .into_iter()
                .map(|(id, kind)| Ok((id, kind.parse().map_err(corrupt)?)))
                .collect::<Result<_, RepositoryError>>()?,
            cards: rows
                .into_iter()
                .map(
                    |(id, name, opening_on, last_closed_month, starts_on, starting, balance)| {
                        CardAccount {
                            id,
                            name,
                            opening_on,
                            last_closed_month,
                            starts_on,
                            starting_balance: starting,
                            balance,
                            movements: movements.remove(&id).unwrap_or_default(),
                        }
                    },
                )
                .collect(),
        })
    }
}
