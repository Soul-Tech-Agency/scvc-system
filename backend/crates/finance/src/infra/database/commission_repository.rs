use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::brokerage_repository::rate_of;
use super::corrupt;
use super::figure_rules::{encontro_shares, reversed_shares};
use crate::application::repositories::traits::commission_repository::{
    CommissionFilter, CommissionPage, CommissionRepository, CommissionTotals,
};
use crate::enterprise::entities::broker_debit::BrokerDebit;
use crate::enterprise::entities::commission::{
    Commission, CommissionLoad, CommissionMark, CommissionRecord,
};
use crate::enterprise::value_objects::commission_origin::{CommissionOrigin, CommissionOriginKind};
use crate::enterprise::value_objects::commission_status::CommissionStatus;

macro_rules! select_commissions {
    () => {
        "SELECT c.id, c.company_id, c.brokerage_id, c.origin, c.origin_id, c.earned_on,
                c.rate_kind, c.rate_value, c.value, c.status, c.created_at
         FROM finance.commissions c"
    };
}

macro_rules! filter_commissions {
    () => {
        " JOIN finance.brokerages b ON b.id = c.brokerage_id
          WHERE c.company_id = $1
            AND ($2::uuid IS NULL OR b.broker_id = $2)
            AND ($3::uuid IS NULL OR b.contract_id = $3)
            AND ($4::uuid IS NULL OR c.brokerage_id = $4)
            AND ($5::text IS NULL OR c.status = $5)
            AND ($6::date IS NULL OR c.earned_on >= $6)
            AND ($7::date IS NULL OR c.earned_on <= $7)"
    };
}

#[derive(sqlx::FromRow)]
struct CommissionRow {
    id: Uuid,
    company_id: Uuid,
    brokerage_id: Uuid,
    origin: String,
    origin_id: Option<Uuid>,
    earned_on: NaiveDate,
    rate_kind: String,
    rate_value: i64,
    value: Option<i64>,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct BrokerDebitRow {
    proposal_id: Uuid,
    commission_id: Uuid,
    created_at: DateTime<Utc>,
    amount: i64,
    seq: i16,
    to_check: bool,
    declined: bool,
}

impl CommissionRow {
    fn into_commission(self) -> Result<Commission, RepositoryError> {
        Commission::restore(CommissionRecord {
            id: self.id,
            company_id: self.company_id,
            brokerage_id: self.brokerage_id,
            origin: CommissionOrigin::new(
                self.origin
                    .parse::<CommissionOriginKind>()
                    .map_err(corrupt)?,
                self.origin_id,
            )
            .map_err(corrupt)?,
            earned_on: self.earned_on,
            rate: rate_of(&self.rate_kind, self.rate_value)?,
            value: self.value,
            status: self.status.parse::<CommissionStatus>().map_err(corrupt)?,
            created_at: self.created_at,
        })
        .map_err(corrupt)
    }
}

fn commissions(rows: Vec<CommissionRow>) -> Result<Vec<Commission>, RepositoryError> {
    rows.into_iter()
        .map(CommissionRow::into_commission)
        .collect()
}

pub struct PgCommissionRepository {
    pool: PgPool,
}

impl PgCommissionRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CommissionRepository for PgCommissionRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Commission>, RepositoryError> {
        sqlx::query_as::<_, CommissionRow>(concat!(
            select_commissions!(),
            " WHERE c.company_id = $1 AND c.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(CommissionRow::into_commission)
        .transpose()
    }

    async fn of_brokerages(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<Commission>, RepositoryError> {
        commissions(
            sqlx::query_as::<_, CommissionRow>(concat!(
                select_commissions!(),
                " WHERE c.company_id = $1 AND c.brokerage_id = ANY($2)
                  ORDER BY c.earned_on, c.created_at, c.id"
            ))
            .bind(company_id)
            .bind(brokerage_ids)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn of_deliveries(
        &self,
        company_id: Uuid,
        origins: &[CommissionOrigin],
    ) -> Result<Vec<Commission>, RepositoryError> {
        let (kinds, ids): (Vec<&str>, Vec<Uuid>) = origins
            .iter()
            .filter_map(|origin| origin.id().map(|id| (origin.kind().as_str(), id)))
            .unzip();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        commissions(
            sqlx::query_as::<_, CommissionRow>(concat!(
                "SELECT * FROM (",
                select_commissions!(),
                " JOIN unnest($2::text[], $3::uuid[]) AS d (origin, origin_id)
                    ON c.origin = d.origin AND c.origin_id = d.origin_id
                  WHERE c.status NOT IN ('canceled', 'reversed') AND c.origin_id IS NOT NULL
                    AND c.company_id = $1
                  UNION ALL ",
                select_commissions!(),
                " JOIN unnest($2::text[], $3::uuid[]) AS d (origin, origin_id)
                    ON c.origin = d.origin AND c.origin_id = d.origin_id
                  WHERE c.status IN ('canceled', 'reversed') AND c.company_id = $1
                ) found ORDER BY created_at, id"
            ))
            .bind(company_id)
            .bind(&kinds)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?,
        )
    }

    async fn not_charged(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT r.commission_id FROM finance.commission_reversals r
             JOIN finance.commissions c ON c.id = r.commission_id AND c.company_id = r.company_id
             WHERE r.company_id = $1 AND c.brokerage_id = ANY($2)
               AND r.reason_code = 'not_charged'",
        )
        .bind(company_id)
        .bind(brokerage_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().collect())
    }

    async fn loads(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CommissionLoad>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, bool, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT c.id, COALESCE(s.ticket_id, s.id, p.id),
                    CASE WHEN r.id IS NOT NULL OR a.ended_at IS NOT NULL THEN true
                         WHEN s.status = 'reverted' AND a.quantity < s.quantity THEN false
                         ELSE COALESCE(s.status, p.status) IN ('canceled', 'reverted') END,
                    COALESCE(r.created_at, u.created_at)
             FROM finance.commissions c
             LEFT JOIN finance.commission_reversals r ON r.commission_id = c.id
             LEFT JOIN finance.sale_allocations a
               ON c.origin = 'sale_allocation' AND a.id = c.origin_id
             LEFT JOIN finance.sales s
               ON s.id = CASE c.origin WHEN 'sale' THEN c.origin_id ELSE a.sale_id END
             LEFT JOIN finance.purchases p ON c.origin = 'purchase' AND p.id = c.origin_id
             LEFT JOIN LATERAL (
               SELECT max(o.created_at) AS created_at
               FROM finance.titles t
               JOIN finance.offsets o ON o.id = t.reversed_by_offset_id
               WHERE t.company_id = c.company_id AND t.origin = 'purchase' AND t.origin_id = p.id
             ) u ON true
             WHERE c.company_id = $1 AND c.brokerage_id = ANY($2)
               AND COALESCE(s.id, p.id) IS NOT NULL
               AND r.reason_code IS DISTINCT FROM 'not_charged'",
        )
        .bind(company_id)
        .bind(brokerage_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(commission_id, id, undone, undone_at)| {
                (
                    commission_id,
                    CommissionLoad {
                        id,
                        undone,
                        undone_at,
                    },
                )
            })
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CommissionFilter,
        page: &PageRequest,
    ) -> Result<CommissionPage, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let items = commissions(
            sqlx::query_as::<_, CommissionRow>(concat!(
                select_commissions!(),
                filter_commissions!(),
                " ORDER BY c.earned_on DESC, c.created_at DESC, c.id DESC LIMIT $8 OFFSET $9"
            ))
            .bind(company_id)
            .bind(filter.broker_id)
            .bind(filter.contract_id)
            .bind(filter.brokerage_id)
            .bind(status)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?,
        )?;
        let (total, earned, without_due_date, open, settled, settled_by_encontro): (i64, i64, i64, i64, i64, i64) =
            sqlx::query_as(concat!(
                "WITH marks AS (
                   SELECT m.commission_id, SUM(m.amount) AS amount
                   FROM finance.settlement_commissions m
                   JOIN finance.settlements s ON s.id = m.settlement_id AND s.deleted_at IS NULL
                   WHERE m.company_id = $1
                   GROUP BY m.commission_id
                 ), marked AS (
                   SELECT k.id, k.brokerage_id, k.earned_on, k.created_at, k.value,
                          LEAST(k.value, COALESCE(m.amount, 0)) AS marked
                   FROM finance.commissions k
                   LEFT JOIN marks m ON m.commission_id = k.id
                   WHERE k.company_id = $1 AND k.status IN ('earned', 'reverted')
                 ), counted AS (
                   SELECT k.id, k.brokerage_id, k.value, k.marked,
                          SUM(k.marked) OVER (PARTITION BY k.brokerage_id) AS all_marked,
                          COALESCE(SUM(k.value - k.marked) OVER (
                            PARTITION BY k.brokerage_id
                            ORDER BY k.earned_on, k.created_at, k.id
                            ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0) AS before
                   FROM marked k
                 ), paid AS (
                   SELECT t.origin_id AS brokerage_id, SUM(i.settled - COALESCE(r.amount, 0))
                            - CASE WHEN EXISTS (
                                SELECT 1 FROM finance.commissions e
                                WHERE e.company_id = $1 AND e.brokerage_id = t.origin_id
                                  AND e.status = 'reversed')
                              THEN GREATEST(SUM(i.amount) - COALESCE((
                                SELECT SUM(e.value) FROM counted e
                                WHERE e.brokerage_id = t.origin_id), 0), 0)
                              ELSE 0 END AS settled,
                          COALESCE(SUM(x.amount), 0) AS encontro
                   FROM finance.titles t
                   JOIN finance.installments i ON i.title_id = t.id
                   LEFT JOIN ",
                reversed_shares!(),
                " r ON r.title_id = i.title_id AND r.installment_number = i.number
                   LEFT JOIN ",
                encontro_shares!(),
                " x
                     ON x.title_id = i.title_id AND x.installment_number = i.number
                   WHERE t.company_id = $1 AND t.origin = 'brokerage' AND t.deleted_at IS NULL
                   GROUP BY t.origin_id
                 ), shares AS (
                   SELECT k.id, k.value,
                          k.marked + LEAST(k.value - k.marked, GREATEST(
                            COALESCE(p.settled, 0) - k.all_marked - k.before, 0)) AS share,
                          LEAST(k.value - k.marked,
                                GREATEST(COALESCE(p.encontro, 0) - k.before, 0)) AS encontro
                   FROM counted k
                   LEFT JOIN paid p ON p.brokerage_id = k.brokerage_id
                 )
                 SELECT count(*)::bigint,
                        COALESCE(SUM(s.value), 0)::bigint,
                        COALESCE(SUM(s.value) FILTER (WHERE b.due_on IS NULL), 0)::bigint,
                        COALESCE(SUM(s.value - s.share) FILTER (WHERE b.due_on IS NOT NULL), 0)::bigint,
                        COALESCE(SUM(s.share) FILTER (WHERE b.due_on IS NOT NULL), 0)::bigint,
                        COALESCE(SUM(LEAST(s.encontro, s.share))
                          FILTER (WHERE b.due_on IS NOT NULL), 0)::bigint
                 FROM finance.commissions c
                 LEFT JOIN shares s ON s.id = c.id",
                filter_commissions!()
            ))
            .bind(company_id)
            .bind(filter.broker_id)
            .bind(filter.contract_id)
            .bind(filter.brokerage_id)
            .bind(status)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .fetch_one(&self.pool)
            .await?;
        Ok(CommissionPage {
            items,
            total,
            totals: CommissionTotals {
                earned,
                without_due_date,
                open,
                settled,
                settled_by_encontro,
            },
        })
    }

    async fn last_undone_at(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(
               GREATEST(
                 (SELECT max(p.created_at) FROM finance.broker_debit_proposals p
                  WHERE p.company_id = $1 AND p.brokerage_id = $2),
                 max(r.created_at) FILTER (WHERE r.had_payment)),
               max(r.created_at) FILTER (WHERE r.had_payment IS NULL))
             FROM finance.commission_reversals r
             JOIN finance.commissions c ON c.id = r.commission_id AND c.company_id = r.company_id
             WHERE r.company_id = $1 AND c.brokerage_id = $2",
        )
        .bind(company_id)
        .bind(brokerage_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn broker_debits(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Vec<BrokerDebit>, RepositoryError> {
        let rows: Vec<BrokerDebitRow> = sqlx::query_as(
            "SELECT p.id AS proposal_id, p.commission_id, p.created_at,
                    COALESCE(last.amount, p.amount) AS amount,
                    COALESCE(last.seq, 0::smallint) AS seq,
                    COALESCE(last.kind = 'to_check', false) AS to_check,
                    COALESCE((SELECT d.kind = 'declined' FROM finance.broker_debit_events d
                              WHERE d.proposal_id = p.id AND d.company_id = p.company_id
                                AND d.kind IN ('declined', 'reopened')
                              ORDER BY d.seq DESC LIMIT 1), false) AS declined
             FROM finance.broker_debit_proposals p
             LEFT JOIN LATERAL (SELECT e.amount, e.seq, e.kind FROM finance.broker_debit_events e
                                WHERE e.proposal_id = p.id AND e.company_id = p.company_id
                                ORDER BY e.seq DESC LIMIT 1) last ON true
             WHERE p.company_id = $1 AND p.brokerage_id = $2",
        )
        .bind(company_id)
        .bind(brokerage_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| BrokerDebit {
                proposal_id: row.proposal_id,
                company_id,
                commission_id: row.commission_id,
                created_at: row.created_at,
                amount: row.amount,
                seq: row.seq,
                declined: row.declined,
                to_check: row.to_check,
            })
            .collect())
    }

    async fn brokerage_of_debit(
        &self,
        company_id: Uuid,
        proposal_id: Uuid,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT brokerage_id FROM finance.broker_debit_proposals
             WHERE company_id = $1 AND id = $2",
        )
        .bind(company_id)
        .bind(proposal_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn paid_marks(
        &self,
        company_id: Uuid,
        brokerage_ids: &[Uuid],
    ) -> Result<Vec<CommissionMark>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
            "SELECT m.settlement_id, m.commission_id, m.amount
             FROM finance.settlement_commissions m
             JOIN finance.settlements s ON s.id = m.settlement_id AND s.deleted_at IS NULL
             JOIN finance.commissions c ON c.id = m.commission_id
             WHERE m.company_id = $1 AND c.brokerage_id = ANY($2)",
        )
        .bind(company_id)
        .bind(brokerage_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(settlement_id, commission_id, amount)| CommissionMark {
                company_id,
                settlement_id,
                commission_id,
                amount,
            })
            .collect())
    }
}
