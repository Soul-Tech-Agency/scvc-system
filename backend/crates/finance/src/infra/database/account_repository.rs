use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::account_repository::{
    AccountCloseView, AccountRepository, AccountTotals, AccountView, RemovedAccountView,
};
use crate::enterprise::entities::account::{Account, AccountRecord, BankDetails};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::statement_mode::StatementMode;

macro_rules! select_accounts {
    () => {
        "SELECT a.id, a.company_id, a.name, a.kind, a.opening_balance, a.opening_on, a.version,
                a.created_at, a.deleted_at, a.restored_at, b.bank_code, b.branch, b.number,
                (a.opening_balance + COALESCE((
                   SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                   FROM finance.transactions t
                   WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0))::bigint AS balance,
                EXISTS (SELECT 1 FROM finance.transactions t WHERE t.account_id = a.id)
                  AS has_transactions,
                EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id) AS has_bills,
                s.statement_mode, s.first_close_month,
                COALESCE(s.version, 0) AS close_settings_version,
                (SELECT max(c.month) FROM finance.account_period_closes c
                 WHERE c.company_id = a.company_id AND c.account_id = a.id
                   AND c.reopened_at IS NULL) AS last_closed_month
         FROM finance.accounts a
         LEFT JOIN finance.bank_accounts b ON b.account_id = a.id
         LEFT JOIN finance.account_close_settings s
           ON s.account_id = a.id AND s.company_id = a.company_id"
    };
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    opening_balance: i64,
    opening_on: NaiveDate,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    restored_at: Option<DateTime<Utc>>,
    bank_code: Option<String>,
    branch: Option<String>,
    number: Option<String>,
    balance: i64,
    has_transactions: bool,
    has_bills: bool,
    statement_mode: Option<String>,
    first_close_month: Option<NaiveDate>,
    close_settings_version: i64,
    last_closed_month: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct RemovedAccountRow {
    #[sqlx(flatten)]
    account: AccountRow,
    shared: bool,
}

impl AccountRow {
    fn into_view(self) -> Result<AccountView, RepositoryError> {
        let bank = match (&self.bank_code, &self.branch, &self.number) {
            (Some(code), Some(branch), Some(number)) => {
                Some(BankDetails::new(code, branch, number).map_err(corrupt)?)
            }
            _ => None,
        };
        let kind = self.kind.parse::<AccountKind>().map_err(corrupt)?;
        let setting = self
            .statement_mode
            .as_deref()
            .map(str::parse::<StatementMode>)
            .transpose()
            .map_err(corrupt)?;
        let account = Account::restore(AccountRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            kind,
            bank,
            opening_balance: self.opening_balance,
            opening_on: self.opening_on,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            restored_at: self.restored_at,
        })
        .map_err(corrupt)?;
        Ok(AccountView {
            account,
            balance: self.balance,
            has_transactions: self.has_transactions,
            has_bills: self.has_bills,
            close: AccountCloseView {
                setting,
                statement_mode: StatementMode::of(kind, setting),
                first_close_month: self.first_close_month,
                version: self.close_settings_version,
                last_closed_month: self.last_closed_month,
            },
        })
    }
}

pub struct PgAccountRepository {
    pool: PgPool,
}

impl PgAccountRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn fetch(
        &self,
        query: &'static str,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        sqlx::query_as::<_, AccountRow>(query)
            .bind(company_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .map(AccountRow::into_view)
            .transpose()
    }
}

#[async_trait]
impl AccountRepository for PgAccountRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Account>, RepositoryError> {
        Ok(self.view(company_id, id).await?.map(|view| view.account))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Account>, RepositoryError> {
        Ok(self
            .fetch(
                concat!(select_accounts!(), " WHERE a.company_id = $1 AND a.id = $2"),
                company_id,
                id,
            )
            .await?
            .map(|view| view.account))
    }

    async fn view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        self.fetch(
            concat!(
                select_accounts!(),
                " WHERE a.company_id = $1 AND a.id = $2 AND a.deleted_at IS NULL"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<AccountKind>,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError> {
        let kind = kind.map(|kind| kind.as_str());
        let items = sqlx::query_as::<_, AccountRow>(concat!(
            select_accounts!(),
            " WHERE a.company_id = $1 AND a.deleted_at IS NULL
                AND ($4::text IS NULL OR a.kind = $4)
              ORDER BY a.name, a.id LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .bind(kind)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(AccountRow::into_view)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.accounts
             WHERE company_id = $1 AND deleted_at IS NULL AND ($2::text IS NULL OR kind = $2)",
        )
        .bind(company_id)
        .bind(kind)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn totals(&self, company_id: Uuid) -> Result<AccountTotals, RepositoryError> {
        let (balance, cards_owed) = sqlx::query_as(
            "SELECT COALESCE(SUM(balance) FILTER (WHERE NOT has_bills), 0)::bigint,
                    COALESCE(SUM(GREATEST(-balance, 0)) FILTER (WHERE has_bills), 0)::bigint
             FROM (
               SELECT k.card_id IS NOT NULL AS has_bills, a.opening_balance + COALESCE((
                        SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                        FROM finance.transactions t
                        WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0) AS balance
               FROM finance.accounts a
               LEFT JOIN finance.credit_cards k ON k.account_id = a.id
               WHERE a.company_id = $1 AND a.deleted_at IS NULL
             ) balances",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(AccountTotals {
            balance,
            cards_owed,
        })
    }

    async fn view_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        self.fetch(
            concat!(
                select_accounts!(),
                " WHERE a.company_id = $1 AND a.id = $2 AND a.deleted_at IS NOT NULL
                   AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)"
            ),
            company_id,
            id,
        )
        .await
    }

    async fn list_removed(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<RemovedAccountView>, RepositoryError> {
        let items = sqlx::query_as::<_, RemovedAccountRow>(concat!(
            "SELECT r.*, EXISTS (
               SELECT 1 FROM finance.account_offers o
               WHERE o.account_company_id = r.company_id AND o.account_id = r.id
                 AND o.withdrawn_at IS NULL) AS shared
             FROM (",
            select_accounts!(),
            " WHERE a.company_id = $1 AND a.deleted_at IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)) r
              ORDER BY r.deleted_at DESC, r.id LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(RemovedAccountView {
                view: row.account.into_view()?,
                shared: row.shared,
            })
        })
        .collect::<Result<_, RepositoryError>>()?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.accounts a
             WHERE a.company_id = $1 AND a.deleted_at IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, RepositoryError> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, name FROM finance.accounts WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn closed_through(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT account_id, max(month) FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = ANY($2) AND reopened_at IS NULL
             GROUP BY account_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn ever_removed_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM finance.accounts
             WHERE company_id = $1 AND id = ANY($2)
               AND (deleted_at IS NOT NULL OR restored_at IS NOT NULL)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn live_month_closes(
        &self,
        company_id: Uuid,
        from: NaiveDate,
    ) -> Result<Vec<NaiveDate>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT month FROM finance.month_closes
             WHERE company_id = $1 AND month >= date_trunc('month', $2::date)::date
               AND reopened_at IS NULL
             ORDER BY month",
        )
        .bind(company_id)
        .bind(from)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn has_transactions(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.transactions WHERE company_id = $1 AND account_id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn first_transaction_on(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<NaiveDate>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT MIN(occurred_on) FROM finance.transactions
             WHERE company_id = $1 AND account_id = $2 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.accounts
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3)
               UNION ALL
               SELECT 1 FROM finance.cards
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }
}
