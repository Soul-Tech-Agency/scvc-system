use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use super::figure_rules::{reversed_shares, withheld_pieces};
use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, GuideFilter, PurchaseWithholdingFilter, PurchaseWithholdingRepository, WaitingGuide,
    WaitingPurchase, WithheldEntry, WithheldPage, WithheldTotal,
};
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

/// One line per guide a withheld amount `w` is on, with what is on it in `piece.amount`.
macro_rules! withheld_from {
    () => {
        concat!(
            " FROM finance.purchase_withholdings w
          JOIN finance.purchases p ON p.id = w.purchase_id
          CROSS JOIN LATERAL (
            SELECT COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
                     AS month
          ) c
          JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1",
            withheld_pieces!()
        )
    };
}

macro_rules! withheld_where {
    () => {
        " WHERE p.company_id = $1 AND w.amount IS NOT NULL AND i.value IS NOT NULL
            AND w.status IN ('withheld', 'reverted')
            AND ($2::date IS NULL OR (CASE WHEN $7 THEN c.month ELSE p.purchased_on END)
                 >= (CASE WHEN $7 THEN date_trunc('month', $2::timestamp)::date ELSE $2 END))
            AND ($3::date IS NULL OR (CASE WHEN $7 THEN c.month ELSE p.purchased_on END) <= $3)
            AND ($4::uuid IS NULL OR w.tax_id = $4)
            AND ($5::uuid IS NULL OR p.producer_id = $5)
            AND ($6::text IS NULL OR w.status = $6)"
    };
}

/// The guide `own` of what a withheld amount has on one: the one it names, or its month's first.
macro_rules! own_guide {
    () => {
        " LEFT JOIN LATERAL (
            SELECT g.id FROM finance.monthly_withholdings m
            JOIN finance.titles g
              ON g.origin = 'monthly_withholding' AND g.origin_id = m.id
             AND g.deleted_at IS NULL
            WHERE m.company_id = p.company_id AND m.tax_id = w.tax_id AND m.month = c.month
              AND (piece.guide_title_id IS NULL OR g.id = piece.guide_title_id)
            ORDER BY g.origin_seq LIMIT 1
          ) own ON true"
    };
}

/// No note is linked to the purchase `p`, whatever its key or date: the same links
/// `competence::sources` reads its month from.
macro_rules! no_note {
    () => {
        "NOT EXISTS (SELECT 1 FROM finance.fiscal_notes fn
                     WHERE fn.company_id = p.company_id AND fn.direction = 'received'
                       AND fn.status = 'active' AND fn.operation = 'purchase'
                       AND fn.operation_id = p.id)
         AND NOT EXISTS (SELECT 1 FROM finance.titles b
                         JOIN finance.fiscal_notes fn
                           ON fn.company_id = b.company_id AND fn.title_id = b.id
                          AND fn.direction = 'received' AND fn.status = 'active'
                         WHERE b.company_id = p.company_id AND b.origin = 'purchase'
                           AND b.origin_id = p.id AND b.deleted_at IS NULL)
         AND NOT EXISTS (SELECT 1 FROM finance.titles b
                         JOIN finance.document_visible_links l
                           ON l.owner_title_id = b.id AND l.company_id = b.company_id
                         JOIN finance.documents d
                           ON d.id = l.document_id AND d.doc_type = 'nota_fiscal'
                          AND d.purged_at IS NULL
                         WHERE b.company_id = p.company_id AND b.origin = 'purchase'
                           AND b.origin_id = p.id AND b.deleted_at IS NULL)"
    };
}

/// The taxes in force of live purchases without a note, each in its guide `t`.
macro_rules! waiting_for_note {
    () => {
        concat!(
            withheld_from!(),
            own_guide!(),
            " JOIN finance.titles t ON t.id = own.id AND t.reversed_by_offset_id IS NULL
              WHERE p.company_id = $1 AND ($2::uuid IS NULL OR t.id = $2)
                AND p.status = 'priced' AND w.status = 'withheld' AND piece.amount > 0 AND ",
            no_note!()
        )
    };
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    purchase_id: Uuid,
    purchased_on: NaiveDate,
    producer_id: Uuid,
    product_id: Uuid,
    gross_value: i64,
    tax_id: Uuid,
    tax_name: String,
    rate: i32,
    amount: i64,
    status: String,
    guide_id: Option<Uuid>,
    competence: NaiveDate,
    competence_source: String,
    competence_pending: Option<NaiveDate>,
    competence_pending_reason: Option<String>,
}

impl EntryRow {
    fn into_entry(self, guides: &[Guide]) -> Result<WithheldEntry, RepositoryError> {
        Ok(WithheldEntry {
            purchase_id: self.purchase_id,
            purchased_on: self.purchased_on,
            producer_id: self.producer_id,
            product_id: self.product_id,
            gross_value: self.gross_value,
            tax_id: self.tax_id,
            tax_name: self.tax_name,
            rate: WithholdingRate::new(self.rate).map_err(corrupt)?,
            amount: self.amount,
            status: self.status.parse::<WithholdingStatus>().map_err(corrupt)?,
            guide: guides
                .iter()
                .find(|guide| Some(guide.title_id) == self.guide_id)
                .cloned(),
            competence: self.competence,
            competence_source: self.competence_source.parse().map_err(corrupt)?,
            competence_pending: self.competence_pending,
            competence_pending_reason: self
                .competence_pending_reason
                .as_deref()
                .map(str::parse)
                .transpose()
                .map_err(corrupt)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct GuideRow {
    title_id: Uuid,
    description: String,
    tax_name: String,
    month: NaiveDate,
    number: i64,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
    reversed: i64,
    difference: i64,
}

#[derive(sqlx::FromRow)]
struct TotalRow {
    tax_id: Uuid,
    name: String,
    amount: i64,
    reverted: i64,
}

#[derive(sqlx::FromRow)]
struct WaitingGuideRow {
    title_id: Uuid,
    title_description: String,
    month: NaiveDate,
    due_on: NaiveDate,
    paid: bool,
    amount: i64,
    purchase_ids: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct WaitingPurchaseRow {
    purchase_id: Uuid,
    producer_id: Uuid,
    purchased_on: NaiveDate,
    product_id: Uuid,
    gross_value: i64,
    tax_name: String,
    rate: i32,
    amount: i64,
    producer_note: Option<String>,
}

pub struct PgPurchaseWithholdingRepository {
    pool: PgPool,
}

impl PgPurchaseWithholdingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurchaseWithholdingRepository for PgPurchaseWithholdingRepository {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseWithholdingFilter,
        page: &PageRequest,
    ) -> Result<WithheldPage, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let rows = sqlx::query_as::<_, EntryRow>(concat!(
            "SELECT p.id AS purchase_id, p.purchased_on, p.producer_id, p.product_id,
                    i.value AS gross_value, w.tax_id, w.name AS tax_name, w.rate, piece.amount,
                    w.status, own.id AS guide_id, c.month AS competence,
                    COALESCE(p.competence_source, 'purchased_on') AS competence_source,
                    p.competence_pending, p.competence_pending_reason",
            withheld_from!(),
            own_guide!(),
            withheld_where!(),
            " ORDER BY p.purchased_on DESC, p.created_at DESC, p.id DESC, w.name, w.tax_id,
                       piece.guide_title_id NULLS FIRST
              LIMIT $8 OFFSET $9"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let named = GuideFilter::named(rows.iter().filter_map(|row| row.guide_id).collect());
        let guides = self.guides(company_id, &named).await?;
        let items = rows
            .into_iter()
            .map(|row| row.into_entry(&guides))
            .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*)",
            withheld_from!(),
            withheld_where!()
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .fetch_one(&self.pool)
        .await?;
        let totals = sqlx::query_as::<_, TotalRow>(concat!(
            "SELECT w.tax_id, x.name, SUM(piece.amount)::bigint AS amount,
                    COALESCE(SUM(piece.amount) FILTER (WHERE w.status = 'reverted'), 0)::bigint
                      AS reverted",
            withheld_from!(),
            " JOIN finance.withholding_taxes x ON x.id = w.tax_id",
            withheld_where!(),
            " GROUP BY w.tax_id, x.name ORDER BY x.name, w.tax_id"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.producer_id)
        .bind(status)
        .bind(filter.by_competence)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| WithheldTotal {
            tax_id: row.tax_id,
            name: row.name,
            amount: row.amount,
            reverted: row.reverted,
        })
        .collect();
        Ok(WithheldPage {
            items,
            total,
            totals,
        })
    }

    async fn guides(
        &self,
        company_id: Uuid,
        filter: &GuideFilter,
    ) -> Result<Vec<Guide>, RepositoryError> {
        let guides = sqlx::query_as::<_, GuideRow>(concat!(
            "SELECT g.title_id, g.description, g.tax_name, g.month, g.number, n.due_on,
                    n.amount, n.settled, COALESCE(r.amount, 0)::bigint AS reversed,
                    COALESCE(d.amount, 0)::bigint AS difference
             FROM (SELECT t.id AS title_id, t.description, x.name AS tax_name, m.tax_id, m.month,
                          row_number() OVER (PARTITION BY m.id ORDER BY t.origin_seq) AS number
                   FROM finance.monthly_withholdings m
                   JOIN finance.withholding_taxes x ON x.id = m.tax_id
                   JOIN finance.titles t
                     ON t.origin = 'monthly_withholding' AND t.origin_id = m.id
                    AND t.deleted_at IS NULL
                   WHERE m.company_id = $1
                     AND ($2::date IS NULL OR m.month >= date_trunc('month', $2::timestamp)::date)
                     AND ($3::date IS NULL OR m.month <= $3)
                     AND ($4::uuid IS NULL OR m.tax_id = $4)) g
             CROSS JOIN LATERAL (
               SELECT SUM(i.amount)::bigint AS amount, SUM(i.settled)::bigint AS settled,
                      COALESCE(MIN(i.due_on) FILTER (WHERE i.settled < i.amount),
                               (array_agg(i.due_on ORDER BY i.number DESC))[1]) AS due_on
               FROM finance.installments i WHERE i.title_id = g.title_id
             ) n
             LEFT JOIN (SELECT v.title_id, SUM(v.amount) AS amount
                        FROM ",
            reversed_shares!(),
            " v GROUP BY v.title_id) r ON r.title_id = g.title_id
             LEFT JOIN (SELECT own.id AS title_id, SUM(piece.amount) AS amount",
            withheld_from!(),
            own_guide!(),
            " WHERE p.company_id = $1 AND w.status = 'reverted'
                AND ($5::uuid[] IS NULL OR own.id = ANY($5))
              GROUP BY own.id) d ON d.title_id = g.title_id
             WHERE $5::uuid[] IS NULL OR g.title_id = ANY($5)
             ORDER BY g.month, g.tax_name, g.tax_id, g.number"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.tax_id)
        .bind(filter.title_ids.as_deref())
        .fetch_all(&self.pool)
        .await?;
        Ok(guides
            .into_iter()
            .map(|row| Guide {
                title_id: row.title_id,
                description: row.description,
                tax_name: row.tax_name,
                month: row.month,
                number: row.number,
                due_on: row.due_on,
                amount: row.amount,
                settled: row.settled,
                reversed: row.reversed,
                difference: row.difference,
            })
            .collect())
    }

    async fn guides_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Option<Uuid>,
    ) -> Result<Vec<WaitingGuide>, RepositoryError> {
        let guides = sqlx::query_as::<_, WaitingGuideRow>(concat!(
            "SELECT g.title_id, g.title_description, g.month, s.due_on, s.paid, g.amount,
                    g.purchase_ids
             FROM (SELECT t.id AS title_id, t.description AS title_description, c.month,
                          SUM(piece.amount)::bigint AS amount,
                          array_agg(p.id ORDER BY p.id) AS purchase_ids",
            waiting_for_note!(),
            " GROUP BY t.id, t.description, c.month) g
             CROSS JOIN LATERAL (
               SELECT COALESCE(MIN(n.due_on) FILTER (WHERE n.settled < n.amount),
                               (array_agg(n.due_on ORDER BY n.number DESC))[1]) AS due_on,
                      bool_and(n.settled >= n.amount) AS paid
               FROM finance.installments n WHERE n.title_id = g.title_id
             ) s
             ORDER BY s.due_on, g.title_description, g.title_id"
        ))
        .bind(company_id)
        .bind(title_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(guides
            .into_iter()
            .map(|row| WaitingGuide {
                title_id: row.title_id,
                title_description: row.title_description,
                month: row.month,
                due_on: row.due_on,
                paid: row.paid,
                amount: row.amount,
                purchase_ids: row.purchase_ids,
            })
            .collect())
    }

    async fn has_note(&self, company_id: Uuid, purchase_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(concat!(
            "SELECT EXISTS (SELECT 1 FROM finance.purchases p
                            WHERE p.company_id = $1 AND p.id = $2 AND NOT (",
            no_note!(),
            "))"
        ))
        .bind(company_id)
        .bind(purchase_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn purchases_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<WaitingPurchase>, RepositoryError> {
        let items = sqlx::query_as::<_, WaitingPurchaseRow>(concat!(
            "SELECT p.id AS purchase_id, p.producer_id, p.purchased_on, p.product_id,
                    i.value AS gross_value, w.name AS tax_name, w.rate, piece.amount,
                    p.producer_note",
            waiting_for_note!(),
            " ORDER BY p.purchased_on, p.created_at, p.id LIMIT $3 OFFSET $4"
        ))
        .bind(company_id)
        .bind(title_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(WaitingPurchase {
                purchase_id: row.purchase_id,
                producer_id: row.producer_id,
                purchased_on: row.purchased_on,
                product_id: row.product_id,
                gross_value: row.gross_value,
                tax_name: row.tax_name,
                rate: WithholdingRate::new(row.rate).map_err(corrupt)?,
                amount: row.amount,
                producer_note: row
                    .producer_note
                    .as_deref()
                    .map(str::parse)
                    .transpose()
                    .map_err(corrupt)?,
            })
        })
        .collect::<Result<_, RepositoryError>>()?;
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", waiting_for_note!()))
            .bind(company_id)
            .bind(title_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page { items, total })
    }
}
