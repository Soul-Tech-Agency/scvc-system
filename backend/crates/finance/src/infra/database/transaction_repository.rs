use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::credit_card_repository::{is_payroll_entry, payroll_joins};
use super::document_repository::is_payroll_payment;
use super::payroll_records::is_intercompany_payroll_title;
use super::title_repository::like_pattern;
use crate::application::repositories::traits::transaction_repository::{
    AdvanceSearch, EntryAdvance, PeriodBalance, TransactionEntry, TransactionFilter,
    TransactionRepository,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionRecord};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

macro_rules! select_transactions {
    () => {
        "SELECT id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, category_id, planting_id, version, created_at, deleted_at,
                reversal_reason
         FROM finance.transactions"
    };
}

macro_rules! entries {
    () => {
        concat!(
            "WITH ledger AS (
           SELECT t.id, t.company_id, t.account_id, t.direction, t.amount, t.occurred_on,
                  t.description, t.origin, t.origin_id, t.category_id, t.planting_id, t.version,
                  t.created_at, t.deleted_at, t.reversal_reason
           FROM finance.transactions t
           WHERE t.company_id = $1
             AND (t.deleted_at IS NULL OR ($9::boolean AND t.origin IN ('manual', 'transfer')))
             AND ($2::uuid IS NULL OR t.account_id = $2)
         ), entries AS (
           SELECT t.*, s.title_id,
                  CASE WHEN pc.id IS NULL THEN COALESCE(t.category_id, ti.category_id) END
                    AS effective_category_id,
                  pc.id IS NOT NULL AS customer_credit,
                  other.account_id AS counterpart_account_id,
                  ca.contract_id AS advance_contract_id, ca.linked AS advance_linked,
                  CASE WHEN $10::boolean THEN (SELECT ",
            is_payroll_entry!(),
            " FROM (VALUES (1)) one (line)",
            payroll_joins!(),
            ") ELSE false END AS payroll_hidden
           FROM ledger t
           LEFT JOIN finance.settlements s ON t.origin = 'settlement' AND s.id = t.origin_id
           LEFT JOIN finance.partner_credits pc ON pc.settlement_id = s.id
           LEFT JOIN finance.titles ti ON ti.id = s.title_id
           LEFT JOIN finance.contract_advances ca
             ON t.origin = 'manual' AND ca.transaction_id = t.id AND ca.company_id = t.company_id
            AND ca.reversed_at IS NULL
           LEFT JOIN finance.transactions other
             ON t.origin IN ('transfer', 'card_bill') AND other.origin IN ('transfer', 'card_bill')
            AND other.origin = t.origin
            AND other.origin_id = t.origin_id AND other.id <> t.id
         )"
        )
    };
}

macro_rules! filter_entries {
    () => {
        " WHERE ($3::date IS NULL OR occurred_on >= $3)
            AND ($4::date IS NULL OR occurred_on <= $4)
            AND ($5::text IS NULL OR direction = $5)
            AND ($6::uuid IS NULL OR effective_category_id = $6)
            AND ($7::uuid IS NULL OR id = $7)
            AND ($8::uuid IS NULL OR planting_id = $8)
            AND (($6::uuid IS NULL AND $8::uuid IS NULL) OR NOT payroll_hidden)"
    };
}

macro_rules! linkable_entries {
    () => {
        " FROM finance.transactions t
          JOIN finance.accounts a ON a.id = t.account_id AND a.company_id = t.company_id
          WHERE t.company_id = $1 AND t.deleted_at IS NULL AND t.origin = 'manual'
            AND a.kind <> 'card' AND t.direction = $2
            AND ($3::text IS NULL OR t.description ILIKE $3 ESCAPE '\\' OR t.amount = $4::bigint)
            AND ($5::uuid IS NULL OR t.id = $5)
            AND NOT EXISTS (SELECT 1 FROM finance.categories c
                            WHERE c.company_id = t.company_id AND c.id = t.category_id
                              AND c.is_payroll)
            AND NOT EXISTS (SELECT 1 FROM finance.card_bill_payments b
                            WHERE b.company_id = t.company_id
                              AND b.interest_transaction_id = t.id AND b.reversed_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM finance.contract_advances ca
                            WHERE ca.company_id = t.company_id AND ca.transaction_id = t.id
                              AND ca.reversed_at IS NULL)
            AND NOT EXISTS (SELECT 1 FROM finance.contract_advance_moves m
                            WHERE m.company_id = t.company_id AND m.transaction_id = t.id
                              AND m.reversed_at IS NULL)"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct TransactionRow {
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
    planting_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

impl TransactionRow {
    pub(super) fn into_transaction(self) -> Result<Transaction, RepositoryError> {
        Transaction::restore(TransactionRecord {
            id: self.id,
            company_id: self.company_id,
            account_id: self.account_id,
            direction: self.direction.parse::<CashDirection>().map_err(corrupt)?,
            amount: self.amount,
            occurred_on: self.occurred_on,
            description: self.description,
            origin: TransactionOrigin::new(&self.origin, self.origin_id, self.category_id)
                .map_err(corrupt)?,
            planting_id: self.planting_id,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            reversal_reason: self.reversal_reason,
        })
        .map_err(corrupt)
    }
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    #[sqlx(flatten)]
    transaction: TransactionRow,
    balance_after: i64,
    title_id: Option<Uuid>,
    effective_category_id: Option<Uuid>,
    counterpart_account_id: Option<Uuid>,
    customer_credit: bool,
    payroll_hidden: bool,
    advance_contract_id: Option<Uuid>,
    advance_linked: Option<bool>,
}

impl EntryRow {
    fn into_entry(self) -> Result<TransactionEntry, RepositoryError> {
        Ok(TransactionEntry {
            transaction: self.transaction.into_transaction()?,
            balance_after: self.balance_after,
            category_id: self.effective_category_id,
            title_id: self.title_id,
            counterpart_account_id: self.counterpart_account_id,
            customer_credit: self.customer_credit,
            payroll_hidden: self.payroll_hidden,
            advance: self.advance_contract_id.zip(self.advance_linked).map(
                |(contract_id, linked)| EntryAdvance {
                    contract_id,
                    linked,
                },
            ),
        })
    }
}

pub struct PgTransactionRepository {
    pool: PgPool,
}

impl PgTransactionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn entries(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<TransactionEntry>, RepositoryError> {
        let direction = filter.direction.map(|direction| direction.as_str());
        let items = sqlx::query_as::<_, EntryRow>(concat!(
            entries!(),
            ", page AS (
               SELECT * FROM entries",
            filter_entries!(),
            " ORDER BY occurred_on DESC, created_at DESC, id DESC LIMIT $11 OFFSET $12
             ), starts AS MATERIALIZED (
               SELECT s.account_id, s.first_day, s.last_day,
                      a.opening_balance + COALESCE((
                        SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                        FROM finance.transactions t
                        WHERE t.company_id = $1 AND t.account_id = s.account_id
                          AND t.deleted_at IS NULL AND t.occurred_on < s.first_day), 0) AS balance
               FROM (SELECT account_id, min(occurred_on) AS first_day, max(occurred_on) AS last_day
                     FROM page GROUP BY account_id) s
               JOIN finance.accounts a ON a.id = s.account_id
             ), balances AS (
               SELECT t.id,
                      (s.balance + SUM(CASE WHEN t.deleted_at IS NOT NULL THEN 0
                                            WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                         OVER (PARTITION BY t.account_id ORDER BY t.occurred_on, t.created_at, t.id))::bigint
                        AS balance_after
               FROM starts s
               JOIN finance.transactions t ON t.account_id = s.account_id
                AND t.occurred_on BETWEEN s.first_day AND s.last_day
               WHERE t.company_id = $1 AND (t.deleted_at IS NULL OR $9)
             )
             SELECT page.*, balances.balance_after
             FROM page JOIN balances ON balances.id = page.id
             ORDER BY page.occurred_on DESC, page.created_at DESC, page.id DESC"
        ))
        .persistent(false)
        .bind(company_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(direction)
        .bind(filter.category_id)
        .bind(id)
        .bind(filter.planting_id)
        .bind(filter.reversed)
        .bind(filter.hide_pay)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(EntryRow::into_entry)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            entries!(),
            " SELECT count(*) FROM entries",
            filter_entries!()
        ))
        .persistent(false)
        .bind(company_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(direction)
        .bind(filter.category_id)
        .bind(id)
        .bind(filter.planting_id)
        .bind(filter.reversed)
        .bind(filter.hide_pay)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }
}

#[async_trait]
impl TransactionRepository for PgTransactionRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        sqlx::query_as::<_, TransactionRow>(concat!(
            select_transactions!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TransactionRow::into_transaction)
        .transpose()
    }

    async fn entry(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TransactionEntry>, RepositoryError> {
        let page = PageRequest::new(Some(1), Some(1)).map_err(corrupt)?;
        Ok(self
            .entries(company_id, &TransactionFilter::default(), Some(id), &page)
            .await?
            .items
            .into_iter()
            .next())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TransactionFilter,
        page: &PageRequest,
    ) -> Result<Page<TransactionEntry>, RepositoryError> {
        self.entries(company_id, filter, None, page).await
    }

    async fn linkable_as_advance(
        &self,
        company_id: Uuid,
        search: &AdvanceSearch,
        page: &PageRequest,
    ) -> Result<Page<Transaction>, RepositoryError> {
        let text = like_pattern(search.text.as_deref());
        let items = sqlx::query_as::<_, TransactionRow>(concat!(
            "SELECT t.id, t.company_id, t.account_id, t.direction, t.amount, t.occurred_on,
                    t.description, t.origin, t.origin_id, t.category_id, t.planting_id, t.version,
                    t.created_at, t.deleted_at, t.reversal_reason",
            linkable_entries!(),
            " ORDER BY t.occurred_on DESC, t.created_at DESC, t.id DESC LIMIT $6 OFFSET $7"
        ))
        .bind(company_id)
        .bind(search.direction.as_str())
        .bind(&text)
        .bind(search.amount)
        .bind(search.id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TransactionRow::into_transaction)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", linkable_entries!()))
            .bind(company_id)
            .bind(search.direction.as_str())
            .bind(&text)
            .bind(search.amount)
            .bind(search.id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page { items, total })
    }

    async fn period_balances(
        &self,
        company_id: Uuid,
        account_id: Option<Uuid>,
        period: &DatePeriod,
    ) -> Result<Vec<PeriodBalance>, RepositoryError> {
        let rows: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
            "SELECT a.id, a.name,
                    (a.opening_balance + COALESCE(SUM(
                       CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END
                     ) FILTER (WHERE t.occurred_on < $3::date), 0))::bigint,
                    (a.opening_balance + COALESCE(SUM(
                       CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END
                     ) FILTER (WHERE $4::date IS NULL OR t.occurred_on <= $4), 0))::bigint
             FROM finance.accounts a
             LEFT JOIN finance.transactions t
               ON t.account_id = a.id AND t.company_id = a.company_id AND t.deleted_at IS NULL
             WHERE a.company_id = $1 AND a.deleted_at IS NULL
               AND ($2::uuid IS NULL OR a.id = $2)
             GROUP BY a.id, a.name, a.opening_balance
             ORDER BY a.name, a.id",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(period.from())
        .bind(period.to())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(account_id, account_name, opening, closing)| PeriodBalance {
                    account_id,
                    account_name,
                    opening,
                    closing,
                },
            )
            .collect())
    }

    async fn of_transfer(
        &self,
        company_id: Uuid,
        transfer_id: Uuid,
    ) -> Result<Vec<Transaction>, RepositoryError> {
        sqlx::query_as::<_, TransactionRow>(concat!(
            select_transactions!(),
            " WHERE company_id = $1 AND origin = 'transfer' AND origin_id = $2
                AND deleted_at IS NULL ORDER BY id"
        ))
        .bind(company_id)
        .bind(transfer_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TransactionRow::into_transaction)
        .collect()
    }

    async fn of_settlement(
        &self,
        company_id: Uuid,
        settlement_id: Uuid,
    ) -> Result<Option<Transaction>, RepositoryError> {
        sqlx::query_as::<_, TransactionRow>(concat!(
            select_transactions!(),
            " WHERE company_id = $1 AND origin = 'settlement' AND origin_id = $2
                AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(settlement_id)
        .fetch_optional(&self.pool)
        .await?
        .map(TransactionRow::into_transaction)
        .transpose()
    }
}
