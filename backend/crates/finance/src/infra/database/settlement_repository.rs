use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::document_repository::is_payroll_payment;
use super::payroll_records::payroll_record_titles;
use crate::application::repositories::traits::settlement_repository::{
    EncontroFilter, EncontroLine, EncontroLineSide, EncontroStatus, ForgivenPayables,
    NotChargedOfTitles, NotChargedShare, PartnerCreditLine, SettlementFilter, SettlementRepository,
};
use crate::enterprise::entities::offset::{Offset, OffsetRecord};
use crate::enterprise::entities::settlement::{Settlement, SettlementRecord};

macro_rules! encontro_from {
    () => {
        " FROM finance.offsets o
          JOIN finance.settlements ps ON ps.offset_id = o.id AND ps.company_id = o.company_id
          JOIN finance.titles p ON p.id = ps.title_id AND p.company_id = o.company_id
            AND p.kind = 'payable'
          JOIN finance.settlements rs ON rs.offset_id = o.id AND rs.company_id = o.company_id
          JOIN finance.titles r ON r.id = rs.title_id AND r.company_id = o.company_id
            AND r.kind = 'receivable'"
    };
}

macro_rules! filter_encontros {
    () => {
        " WHERE o.company_id = $1 AND o.purpose = 'encontro'
            AND ($2::date IS NULL OR o.settled_on >= $2)
            AND ($3::date IS NULL OR o.settled_on <= $3)
            AND ($4::uuid IS NULL OR r.partner_id = $4)
            AND ($5::uuid IS NULL OR o.created_by = $5)
            AND ($6::uuid IS NULL OR p.created_by = $6)
            AND ($7::text IS NULL OR CASE $7::text
                  WHEN 'same' THEN COALESCE(p.created_by = o.created_by, false)
                  WHEN 'different' THEN p.created_by IS NOT NULL
                    AND p.created_by IS DISTINCT FROM o.created_by
                  WHEN 'unknown' THEN p.created_by_kind IS NULL
                  ELSE p.created_by_kind IS NOT DISTINCT FROM $7::text END)
            AND ($8::boolean IS NULL OR (o.deleted_at IS NULL) = $8)
            AND (NOT $9 OR NOT EXISTS (
                  SELECT 1 FROM finance.payroll_titles y
                  WHERE y.company_id = $1 AND y.title_id IN (p.id, r.id)))"
    };
}

#[derive(sqlx::FromRow)]
struct EncontroRow {
    id: Uuid,
    settled_on: NaiveDate,
    amount: i64,
    reason: Option<String>,
    partner_id: Option<Uuid>,
    payable_id: Uuid,
    payable_description: String,
    payable_installment: i16,
    receivable_id: Uuid,
    receivable_description: String,
    receivable_installment: i16,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    created_by_kind: Option<String>,
    payable_created_by: Option<Uuid>,
    payable_created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversed_by: Option<Uuid>,
    reversal_reason: Option<String>,
}

fn live_only(status: EncontroStatus) -> Option<bool> {
    match status {
        EncontroStatus::Live => Some(true),
        EncontroStatus::Reversed => Some(false),
        EncontroStatus::All => None,
    }
}

impl From<EncontroRow> for EncontroLine {
    fn from(row: EncontroRow) -> Self {
        Self {
            offset_id: row.id,
            settled_on: row.settled_on,
            amount: row.amount,
            reason: row.reason,
            partner_id: row.partner_id,
            payable: EncontroLineSide {
                title_id: row.payable_id,
                description: row.payable_description,
                installment_number: row.payable_installment,
            },
            receivable: EncontroLineSide {
                title_id: row.receivable_id,
                description: row.receivable_description,
                installment_number: row.receivable_installment,
            },
            created_by: row.created_by,
            created_at: row.created_at,
            payable_created_by_kind: row.created_by_kind,
            payable_created_by: row.payable_created_by,
            payable_created_at: row.payable_created_at,
            reversed_at: row.deleted_at,
            reversed_by: row.reversed_by,
            reversal_reason: row.reversal_reason,
        }
    }
}

macro_rules! select_settlements {
    () => {
        "SELECT id, company_id, title_id, installment_number, account_id, offset_id,
                intercompany_payment_id, amount, interest, discount, settled_on, created_at,
                deleted_at, reversal_reason, no_money_moved, adjustment_reason
         FROM finance.settlements"
    };
}

macro_rules! filter_settlements {
    () => {
        concat!(
            " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::uuid IS NULL OR title_id = $2)
            AND ($3::uuid IS NULL OR account_id = $3)
            AND ($4::date IS NULL OR settled_on >= $4)
            AND ($5::date IS NULL OR settled_on <= $5)
            AND (NOT $6::boolean OR title_id NOT IN (
                  WITH ",
            payroll_record_titles!(),
            " SELECT p.title_id FROM payroll_record_titles p WHERE p.title_id IS NOT NULL))"
        )
    };
}

#[derive(sqlx::FromRow)]
struct SettlementRow {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    installment_number: i16,
    account_id: Option<Uuid>,
    offset_id: Option<Uuid>,
    intercompany_payment_id: Option<Uuid>,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    no_money_moved: bool,
    adjustment_reason: Option<String>,
}

impl SettlementRow {
    fn into_settlement(self) -> Result<Settlement, RepositoryError> {
        Settlement::restore(SettlementRecord {
            id: self.id,
            company_id: self.company_id,
            title_id: self.title_id,
            installment_number: self.installment_number,
            account_id: self.account_id,
            offset_id: self.offset_id,
            intercompany_payment_id: self.intercompany_payment_id,
            amount: self.amount,
            interest: self.interest,
            discount: self.discount,
            settled_on: self.settled_on,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            reversal_reason: self.reversal_reason,
            no_money_moved: self.no_money_moved,
            adjustment_reason: self.adjustment_reason,
        })
        .map_err(corrupt)
    }
}

macro_rules! select_offsets {
    () => {
        "SELECT id, company_id, purpose, contract_id, sale_id, amount, settled_on, created_at,
                deleted_at, reason, created_by, reversed_by, reversal_reason,
                intercompany_settlement_id, reason_code, purchase_id
         FROM finance.offsets"
    };
}

#[derive(sqlx::FromRow)]
struct OffsetRow {
    id: Uuid,
    company_id: Uuid,
    purpose: String,
    contract_id: Option<Uuid>,
    sale_id: Option<Uuid>,
    amount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    created_by: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversal_reason: Option<String>,
    intercompany_settlement_id: Option<Uuid>,
    reason_code: Option<String>,
    purchase_id: Option<Uuid>,
}

impl OffsetRow {
    fn into_offset(self) -> Result<Offset, RepositoryError> {
        Offset::restore(OffsetRecord {
            id: self.id,
            company_id: self.company_id,
            purpose: self.purpose.parse().map_err(corrupt)?,
            contract_id: self.contract_id,
            sale_id: self.sale_id,
            amount: self.amount,
            settled_on: self.settled_on,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
            reason: self.reason,
            created_by: self.created_by,
            reversed_by: self.reversed_by,
            reversal_reason: self.reversal_reason,
            intercompany_settlement_id: self.intercompany_settlement_id,
            reason_code: self
                .reason_code
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(corrupt)?,
            purchase_id: self.purchase_id,
        })
        .map_err(corrupt)
    }
}

pub struct PgSettlementRepository {
    pool: PgPool,
}

impl PgSettlementRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettlementRepository for PgSettlementRepository {
    async fn partner_credits(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerCreditLine>, RepositoryError> {
        super::partner_credits::find(&self.pool, company_id, Some(partner_id), None).await
    }

    async fn partner_credit(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerCreditLine>, RepositoryError> {
        Ok(
            super::partner_credits::find(&self.pool, company_id, None, Some(id))
                .await?
                .pop(),
        )
    }

    async fn open_partner_credits(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        super::partner_credits::open_total(&self.pool, company_id).await
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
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
        let items = sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            filter_settlements!(),
            " ORDER BY settled_on DESC, created_at DESC, id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.title_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.hide_pay)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.settlements",
            filter_settlements!()
        ))
        .bind(company_id)
        .bind(filter.title_id)
        .bind(filter.account_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.hide_pay)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND title_id = $2 AND deleted_at IS NULL
              ORDER BY settled_on, created_at, id"
        ))
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect()
    }

    async fn reversed_payments(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND title_id = $2 AND deleted_at IS NOT NULL
                AND offset_id IS NULL
              ORDER BY deleted_at, id"
        ))
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect()
    }

    async fn of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND offset_id = $2 AND deleted_at IS NULL
              ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(offset_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect()
    }

    async fn has_offset_history(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        has_offset_history(&mut conn, company_id, title_id).await
    }

    async fn encontros_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<Settlement>, RepositoryError> {
        sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND offset_id IN (
                SELECT o.id FROM finance.settlements m
                JOIN finance.offsets o ON o.id = m.offset_id AND o.company_id = m.company_id
                WHERE m.company_id = $1 AND m.title_id = $2 AND o.purpose = 'encontro')
              ORDER BY settled_on, created_at, id"
        ))
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect()
    }

    async fn has_live_encontro(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.settlements s
               JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
               WHERE s.company_id = $1 AND s.title_id = ANY($2)
                 AND s.deleted_at IS NULL AND o.deleted_at IS NULL
                 AND o.purpose = 'encontro')",
        )
        .bind(company_id)
        .bind(title_ids)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn has_live_not_charged(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.settlements s
               JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
               WHERE s.company_id = $1 AND s.title_id = ANY($2)
                 AND s.deleted_at IS NULL AND o.deleted_at IS NULL
                 AND o.purpose IN ('not_charged', 'creditor_forgave'))",
        )
        .bind(company_id)
        .bind(title_ids)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn not_charged_shares(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedShare>, RepositoryError> {
        if title_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<(Uuid, i16, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT s.title_id, s.installment_number,
                    COALESCE(SUM(s.amount) FILTER (
                      WHERE o.purpose NOT IN ('reversal', 'encontro', 'contract_advance')), 0)::bigint,
                    COALESCE(SUM(s.amount) FILTER (WHERE o.purpose = 'reversal'), 0)::bigint,
                    COALESCE(SUM(s.amount) FILTER (WHERE o.purpose = 'encontro'), 0)::bigint,
                    COALESCE(SUM(s.amount) FILTER (WHERE o.purpose = 'contract_advance'), 0)::bigint
             FROM finance.settlements s
             JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
             WHERE s.company_id = $1 AND s.title_id = ANY($2)
               AND s.deleted_at IS NULL AND o.deleted_at IS NULL
               AND o.purpose IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged',
                                 'reversal', 'encontro', 'contract_advance')
             GROUP BY s.title_id, s.installment_number",
        )
        .bind(company_id)
        .bind(title_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(title_id, installment_number, amount, reversed, encontro, advance)| {
                    NotChargedShare {
                        title_id,
                        installment_number,
                        amount,
                        reversed,
                        encontro,
                        advance,
                    }
                },
            )
            .collect())
    }

    async fn not_charged_of_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<NotChargedOfTitles>, RepositoryError> {
        if title_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        let settlements: Vec<Settlement> = sqlx::query_as::<_, SettlementRow>(concat!(
            select_settlements!(),
            " WHERE company_id = $1 AND title_id = ANY($2)
                AND offset_id IN (
                  SELECT id FROM finance.offsets
                  WHERE company_id = $1
                    AND purpose IN ('not_charged', 'creditor_forgave', 'intercompany_not_charged'))
              ORDER BY settled_on, created_at, id"
        ))
        .bind(company_id)
        .bind(title_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(SettlementRow::into_settlement)
        .collect::<Result<_, _>>()?;
        let mut offset_ids: Vec<Uuid> = settlements
            .iter()
            .filter_map(Settlement::offset_id)
            .collect();
        offset_ids.sort();
        offset_ids.dedup();
        let offsets: Vec<Offset> = sqlx::query_as::<_, OffsetRow>(concat!(
            select_offsets!(),
            " WHERE company_id = $1 AND id = ANY($2) ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(&offset_ids)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(OffsetRow::into_offset)
        .collect::<Result<_, _>>()?;
        let with_commission: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT offset_id FROM finance.commission_reversals
             WHERE company_id = $1 AND offset_id = ANY($2)",
        )
        .bind(company_id)
        .bind(&offset_ids)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(offsets
            .into_iter()
            .map(|offset| NotChargedOfTitles {
                commission_reversed: with_commission.contains(&offset.id()),
                settlements: settlements
                    .iter()
                    .filter(|settlement| settlement.offset_id() == Some(offset.id()))
                    .cloned()
                    .collect(),
                offset,
            })
            .collect())
    }

    async fn live_not_charged_amount(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(SUM(s.amount), 0)::bigint
             FROM finance.settlements s
             JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
             WHERE s.company_id = $1 AND s.title_id = $2
               AND s.deleted_at IS NULL AND o.deleted_at IS NULL
               AND o.purpose IN ('not_charged', 'creditor_forgave')",
        )
        .bind(company_id)
        .bind(title_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn forgiven_payables(
        &self,
        company_id: Uuid,
        category_id: Uuid,
    ) -> Result<ForgivenPayables, RepositoryError> {
        let (count, amount): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*)::bigint, COALESCE(SUM(forgiven.amount), 0)::bigint
             FROM (SELECT SUM(s.amount) AS amount
                   FROM finance.titles t
                   JOIN finance.settlements s
                     ON s.company_id = t.company_id AND s.title_id = t.id AND s.deleted_at IS NULL
                   JOIN finance.offsets o
                     ON o.company_id = s.company_id AND o.id = s.offset_id
                    AND o.deleted_at IS NULL AND o.purpose = 'creditor_forgave'
                   WHERE t.company_id = $1 AND t.category_id = $2
                     AND t.kind = 'payable' AND t.deleted_at IS NULL
                   GROUP BY t.id
                   HAVING SUM(s.amount) > 0) forgiven",
        )
        .bind(company_id)
        .bind(category_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(ForgivenPayables { count, amount })
    }

    async fn offset(&self, company_id: Uuid, id: Uuid) -> Result<Option<Offset>, RepositoryError> {
        sqlx::query_as::<_, OffsetRow>(concat!(
            select_offsets!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(OffsetRow::into_offset)
        .transpose()
    }

    async fn offsets(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Offset>, RepositoryError> {
        sqlx::query_as::<_, OffsetRow>(concat!(
            select_offsets!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(OffsetRow::into_offset)
        .collect()
    }

    async fn encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<EncontroLine>, RepositoryError> {
        let rows = sqlx::query_as::<_, EncontroRow>(concat!(
            "SELECT o.id, o.settled_on, o.amount, o.reason, r.partner_id,
                    p.id AS payable_id, p.description AS payable_description,
                    ps.installment_number AS payable_installment,
                    r.id AS receivable_id, r.description AS receivable_description,
                    rs.installment_number AS receivable_installment,
                    o.created_by, o.created_at, p.created_by_kind,
                    p.created_by AS payable_created_by, p.created_at AS payable_created_at,
                    o.deleted_at, o.reversed_by, o.reversal_reason",
            encontro_from!(),
            filter_encontros!(),
            " ORDER BY o.settled_on DESC, o.created_at DESC, o.id LIMIT $10 OFFSET $11"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.partner_id)
        .bind(filter.created_by)
        .bind(filter.payable_created_by)
        .bind(filter.payable_author.map(|author| author.as_str()))
        .bind(live_only(filter.status))
        .bind(filter.hide_payroll)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(EncontroLine::from).collect())
    }

    async fn count_encontros(
        &self,
        company_id: Uuid,
        filter: &EncontroFilter,
    ) -> Result<i64, RepositoryError> {
        Ok(sqlx::query_scalar(concat!(
            "SELECT count(*)",
            encontro_from!(),
            filter_encontros!()
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.partner_id)
        .bind(filter.created_by)
        .bind(filter.payable_created_by)
        .bind(filter.payable_author.map(|author| author.as_str()))
        .bind(live_only(filter.status))
        .bind(filter.hide_payroll)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn encontro_authors(
        &self,
        company_id: Uuid,
        hide_payroll: bool,
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let every = EncontroFilter::default();
        Ok(sqlx::query_scalar(concat!(
            "SELECT DISTINCT a.id",
            encontro_from!(),
            " CROSS JOIN LATERAL (VALUES (o.created_by), (p.created_by)) AS a(id)",
            filter_encontros!(),
            " AND a.id IS NOT NULL"
        ))
        .bind(company_id)
        .bind(every.period.from())
        .bind(every.period.to())
        .bind(every.partner_id)
        .bind(every.created_by)
        .bind(every.payable_created_by)
        .bind(None::<&str>)
        .bind(None::<bool>)
        .bind(hide_payroll)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn offsets_of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError> {
        sqlx::query_as::<_, OffsetRow>(concat!(
            select_offsets!(),
            " WHERE company_id = $1 AND contract_id = $2 AND purpose = 'barter'
                AND deleted_at IS NULL
              ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(OffsetRow::into_offset)
        .collect()
    }

    async fn offsets_of_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
    ) -> Result<Vec<Offset>, RepositoryError> {
        sqlx::query_as::<_, OffsetRow>(concat!(
            select_offsets!(),
            " WHERE company_id = $1 AND sale_id = $2 AND purpose = 'barter'
                AND deleted_at IS NULL
              ORDER BY created_at, id"
        ))
        .bind(company_id)
        .bind(sale_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(OffsetRow::into_offset)
        .collect()
    }
}

pub(super) async fn has_offset_history(
    conn: &mut sqlx::PgConnection,
    company_id: Uuid,
    title_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.settlements s
           JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
           WHERE s.company_id = $1 AND s.title_id = $2 AND o.purpose <> 'barter')",
    )
    .bind(company_id)
    .bind(title_id)
    .fetch_one(&mut *conn)
    .await?)
}
