use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::figure_rules::left_value;
use crate::application::repositories::traits::contract_repository::{
    AdvanceEntry, AggregateFigure, ContractAdvanceLine, ContractFilter, ContractGroupTotals,
    ContractRepository, ContractTotals, LoadWatch, Removal, RemovalNote,
};
use crate::enterprise::entities::contract::{Contract, ContractRecord};
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::value_left::ValueLeft;

macro_rules! select_contracts {
    () => {
        "SELECT id, company_id, kind, number, partner_id, product_id, harvest_id, quantity,
                agreed_value, pricing, price_per_sack, premium, payment_modality, payment_term_days,
                payment_due_on, delivery_from, delivery_until, notes, closed_at,
                shortfall_owed_by, shortfall_quantity, shortfall_contract_price,
                shortfall_board_price, shortfall_suggested_amount, shortfall_amount, version,
                created_at, deleted_at,
                ARRAY(SELECT b.input_purchase_id FROM finance.barter_purchases b
                      WHERE b.contract_id = finance.contracts.id
                      ORDER BY b.input_purchase_id) AS barter_purchase_ids,
                ARRAY(SELECT cb.partner_id FROM finance.contract_buyers cb
                      WHERE cb.contract_id = finance.contracts.id
                        AND cb.company_id = finance.contracts.company_id
                      ORDER BY cb.partner_id) AS additional_buyer_ids
         FROM finance.contracts"
    };
}

macro_rules! filter_contracts {
    () => {
        " WHERE company_id = $1 AND (deleted_at IS NOT NULL) = $12
            AND ($2::text IS NULL OR kind = $2)
            AND ($3::uuid IS NULL OR partner_id = $3 OR EXISTS (
              SELECT 1 FROM finance.contract_buyers cb
              WHERE cb.contract_id = finance.contracts.id AND cb.company_id = $1
                AND cb.partner_id = $3))
            AND ($4::uuid IS NULL OR product_id = $4)
            AND ($5::uuid IS NULL OR harvest_id = $5)
            AND ($6::text IS NULL OR payment_modality = $6)
            AND ($7::boolean IS NULL OR (closed_at IS NULL) = $7)
            AND ($8::text IS NULL OR lower(number) = lower($8))
            AND ($9::uuid IS NULL OR EXISTS (
              SELECT 1 FROM finance.brokerages b
              WHERE b.contract_id = finance.contracts.id AND b.ended_at IS NULL
                AND b.broker_id = $9))
            AND ($10::boolean IS NULL OR EXISTS (
              SELECT 1 FROM finance.contract_attachments a
              WHERE a.contract_id = finance.contracts.id AND a.removed_at IS NULL) = $10)
            AND ($11::boolean IS NULL OR $11 = CASE
              WHEN finance.contracts.agreed_value IS NOT NULL THEN
              CASE finance.contracts.kind
                WHEN 'purchase' THEN (
                  SELECT COALESCE(SUM(i.value), 0) FROM finance.purchases p
                  JOIN finance.purchase_items i ON i.purchase_id = p.id
                  WHERE p.company_id = finance.contracts.company_id
                    AND p.contract_id = finance.contracts.id
                    AND p.status NOT IN ('canceled', 'reverted'))
                ELSE (
                  SELECT COALESCE(SUM(i.value), 0) FROM finance.sale_allocations a
                  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                  JOIN finance.sale_items i ON i.allocation_id = a.id
                  WHERE a.company_id = finance.contracts.company_id
                    AND a.contract_id = finance.contracts.id
                    AND a.ended_at IS NULL AND s.status <> 'canceled'
                    AND (s.status <> 'reverted' OR a.quantity < s.quantity))
              END >= finance.contracts.agreed_value
              ELSE
              CASE finance.contracts.kind
                WHEN 'purchase' THEN (
                  SELECT COALESCE(SUM(i.quantity), 0) FROM finance.purchases p
                  JOIN finance.purchase_items i ON i.purchase_id = p.id
                  WHERE p.company_id = finance.contracts.company_id
                    AND p.contract_id = finance.contracts.id
                    AND p.status NOT IN ('canceled', 'reverted'))
                ELSE (
                  SELECT COALESCE(SUM(a.quantity), 0) FROM finance.sale_allocations a
                  JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
                  WHERE a.company_id = finance.contracts.company_id
                    AND a.contract_id = finance.contracts.id
                    AND a.ended_at IS NULL AND s.status <> 'canceled'
                    AND (s.status <> 'reverted' OR a.quantity < s.quantity))
              END >= finance.contracts.quantity END)
            AND ($13::boolean IS NULL OR EXISTS (
              SELECT 1 FROM finance.contract_advances v
              WHERE v.company_id = $1 AND v.contract_id = finance.contracts.id
                AND v.reversed_at IS NULL
                AND v.amount > (SELECT COALESCE(SUM(m.amount), 0)
                                FROM finance.contract_advance_moves m
                                WHERE m.company_id = $1 AND m.contract_advance_id = v.id
                                  AND m.reversed_at IS NULL)) = $13)"
    };
}

macro_rules! aggregate_contracts {
    () => {
        concat!(
            "WITH f AS (
               SELECT id, harvest_id, product_id, kind, closed_at, quantity, pricing, price_per_sack,
                      agreed_value
               FROM finance.contracts",
            filter_contracts!(),
            "), alloc AS (
               SELECT p.contract_id, i.quantity, i.price_per_sack
               FROM finance.purchases p JOIN finance.purchase_items i ON i.purchase_id = p.id
               WHERE p.company_id = $1 AND p.status NOT IN ('canceled', 'reverted')
                 AND p.contract_id IN (SELECT id FROM f)
               UNION ALL
               SELECT a.contract_id, a.quantity, NULL::bigint
               FROM finance.sale_allocations a
               JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
               WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
                 AND (s.status <> 'reverted' OR a.quantity < s.quantity)
                 AND a.contract_id IN (SELECT id FROM f)
             ), sale_priced AS (
               SELECT a.contract_id, i.quantity, i.price_per_sack
               FROM finance.sale_allocations a
               JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
               JOIN finance.sale_items i ON i.allocation_id = a.id
               WHERE a.company_id = $1 AND a.ended_at IS NULL AND s.status <> 'canceled'
                 AND (s.status <> 'reverted' OR a.quantity < s.quantity)
                 AND i.price_per_sack IS NOT NULL
                 AND a.contract_id IN (SELECT id FROM f)
             ), delivered AS (
               SELECT contract_id, SUM(dl)::numeric AS dl, SUM(pq)::numeric AS pq, SUM(pa) AS pa
               FROM (
                 SELECT contract_id, SUM(quantity) AS dl,
                        COALESCE(SUM(quantity) FILTER (WHERE price_per_sack IS NOT NULL), 0) AS pq,
                        COALESCE(SUM(quantity::numeric * price_per_sack)
                          FILTER (WHERE price_per_sack IS NOT NULL), 0) AS pa
                 FROM alloc GROUP BY contract_id
                 UNION ALL
                 SELECT contract_id, 0, SUM(quantity), SUM(quantity::numeric * price_per_sack)
                 FROM sale_priced GROUP BY contract_id
               ) parts GROUP BY contract_id
             ), fixed AS (
               SELECT contract_id, SUM(quantity)::numeric AS fq,
                      SUM(quantity::numeric * price_per_sack) AS fa
               FROM finance.fixations
               WHERE company_id = $1 AND contract_id IN (SELECT id FROM f)
               GROUP BY contract_id
             ), base AS (
               SELECT f.harvest_id, f.product_id, f.kind, (f.closed_at IS NULL) AS is_open,
                      f.pricing = 'fixed' AS is_fixed, f.price_per_sack::numeric AS price,
                      COALESCE(f.quantity, 0)::numeric AS q,
                      GREATEST(f.quantity::numeric - COALESCE(d.dl, 0), 0) AS r,
                      COALESCE(d.pq, 0) AS pq, COALESCE(d.pa, 0) AS pa,
                      COALESCE(x.fq, 0) AS fq, COALESCE(x.fa, 0) AS fa,
                      ",
            left_value!("f"),
            " AS left_value
               FROM f
               LEFT JOIN delivered d ON d.contract_id = f.id
               LEFT JOIN fixed x ON x.contract_id = f.id
             ), priced AS (
               SELECT harvest_id, product_id, kind, is_open, q, r, left_value,
                 CASE WHEN is_fixed THEN q
                      WHEN kind = 'sale' THEN LEAST(fq, q)
                      ELSE LEAST(pq, q) END AS c_pq,
                 CASE WHEN is_fixed THEN q * price
                      WHEN kind = 'sale' THEN COALESCE(fa * LEAST(fq, q) / NULLIF(fq, 0), 0)
                      ELSE COALESCE(pa * LEAST(pq, q) / NULLIF(pq, 0), 0) END AS c_pa,
                 CASE WHEN is_fixed THEN r
                      WHEN kind = 'sale' THEN LEAST(GREATEST(fq - pq, 0), r)
                      ELSE 0 END AS m_pq,
                 CASE WHEN is_fixed THEN r * price
                      WHEN kind = 'sale'
                        THEN COALESCE(fa * LEAST(GREATEST(fq - pq, 0), r) / NULLIF(fq, 0), 0)
                      ELSE 0 END AS m_pa
               FROM base
             ), grouped AS (
               SELECT harvest_id, product_id, kind, is_open,
                      SUM(q) AS c_qty, SUM(q - c_pq) AS c_unpriced,
                      ROUND(SUM(c_pa) / 60000) AS c_value,
                      SUM(r) AS m_qty, SUM(r - m_pq) AS m_unpriced,
                      ROUND(SUM(m_pa) / 60000) AS m_value,
                      COUNT(*) FILTER (WHERE left_value > 0) AS v_contracts,
                      SUM(left_value) AS v_left
               FROM priced GROUP BY harvest_id, product_id, kind, is_open
             )
             SELECT harvest_id, product_id, kind, is_open,
                    c_qty::bigint AS c_qty, c_unpriced::bigint AS c_unpriced,
                    CASE WHEN abs(c_value) <= 9223372036854775807 THEN c_value::bigint END AS c_value,
                    m_qty::bigint AS m_qty, m_unpriced::bigint AS m_unpriced,
                    CASE WHEN abs(m_value) <= 9223372036854775807 THEN m_value::bigint END AS m_value,
                    v_contracts, v_left::bigint AS v_left
             FROM grouped"
        )
    };
}

#[derive(sqlx::FromRow)]
struct GroupRow {
    harvest_id: Uuid,
    product_id: Uuid,
    kind: String,
    is_open: bool,
    c_qty: i64,
    c_unpriced: i64,
    c_value: Option<i64>,
    m_qty: i64,
    m_unpriced: i64,
    m_value: Option<i64>,
    v_contracts: i64,
    v_left: i64,
}

impl GroupRow {
    fn into_totals(self) -> Result<ContractGroupTotals, RepositoryError> {
        Ok(ContractGroupTotals {
            harvest_id: self.harvest_id,
            product_id: self.product_id,
            kind: self.kind.parse::<ContractKind>().map_err(corrupt)?,
            open: self.is_open,
            contracted: AggregateFigure {
                quantity: self.c_qty,
                unpriced_quantity: self.c_unpriced,
                value: self.c_value,
            },
            to_move: AggregateFigure {
                quantity: self.m_qty,
                unpriced_quantity: self.m_unpriced,
                value: self.m_value,
            },
            by_value: ValueLeft {
                contracts: self.v_contracts,
                value: self.v_left,
            },
        })
    }
}

pub async fn highest_sequence(
    conn: &mut PgConnection,
    company_id: Uuid,
    kind: ContractKind,
    year: i32,
) -> Result<Option<i64>, RepositoryError> {
    let numbers: Vec<String> = sqlx::query_scalar(
        "SELECT number FROM finance.contracts
         WHERE company_id = $1 AND kind = $2 AND number LIKE $3",
    )
    .bind(company_id)
    .bind(kind.as_str())
    .bind(format!("%/{year}"))
    .fetch_all(&mut *conn)
    .await?;
    Ok(numbers
        .iter()
        .filter_map(|number| ContractNumber::new(number).ok()?.sequence_in(year))
        .max())
}

#[derive(sqlx::FromRow)]
struct ContractRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: Option<i64>,
    agreed_value: Option<i64>,
    pricing: String,
    price_per_sack: Option<i64>,
    premium: Option<i64>,
    payment_modality: String,
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    shortfall_owed_by: Option<String>,
    shortfall_quantity: Option<i64>,
    shortfall_contract_price: Option<i64>,
    shortfall_board_price: Option<i64>,
    shortfall_suggested_amount: Option<i64>,
    shortfall_amount: Option<i64>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    barter_purchase_ids: Vec<Uuid>,
    additional_buyer_ids: Vec<Uuid>,
}

impl ContractRow {
    fn into_contract(self) -> Result<Contract, RepositoryError> {
        let shortfall = match (
            self.shortfall_owed_by.as_deref(),
            self.shortfall_quantity,
            self.shortfall_amount,
        ) {
            (Some(owed_by), Some(quantity), Some(amount)) => Some(ContractShortfall {
                owed_by: owed_by.parse::<ShortfallDebtor>().map_err(corrupt)?,
                quantity,
                contract_price: self.shortfall_contract_price,
                board_price: self.shortfall_board_price,
                suggested_amount: self.shortfall_suggested_amount,
                amount,
            }),
            _ => None,
        };
        Contract::restore(ContractRecord {
            id: self.id,
            company_id: self.company_id,
            kind: self.kind.parse::<ContractKind>().map_err(corrupt)?,
            number: self.number,
            partner_id: self.partner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            quantity: self.quantity,
            agreed_value: self.agreed_value,
            pricing: Pricing::new(&self.pricing, self.price_per_sack).map_err(corrupt)?,
            premium: self.premium,
            payment_modality: self
                .payment_modality
                .parse::<PaymentModality>()
                .map_err(corrupt)?,
            payment_term_days: self.payment_term_days,
            payment_due_on: self.payment_due_on,
            delivery_from: self.delivery_from,
            delivery_until: self.delivery_until,
            notes: self.notes,
            closed_at: self.closed_at,
            shortfall,
            barter_purchase_ids: self.barter_purchase_ids,
            additional_buyer_ids: self.additional_buyer_ids,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

type PricedTotals = (Uuid, i64, i64, Option<i64>, i64, i64);

pub struct PgContractRepository {
    pool: PgPool,
}

impl PgContractRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ContractRepository for PgContractRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Contract>, RepositoryError> {
        sqlx::query_as::<_, ContractRow>(concat!(
            select_contracts!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ContractRow::into_contract)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Contract>, RepositoryError> {
        sqlx::query_as::<_, ContractRow>(concat!(
            select_contracts!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ContractRow::into_contract)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
        page: &PageRequest,
    ) -> Result<Page<Contract>, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let modality = filter.payment_modality.map(|modality| modality.as_str());
        let items = sqlx::query_as::<_, ContractRow>(concat!(
            select_contracts!(),
            filter_contracts!(),
            " ORDER BY deleted_at DESC, created_at DESC, id DESC LIMIT $14 OFFSET $15"
        ))
        .bind(company_id)
        .bind(kind)
        .bind(filter.partner_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(modality)
        .bind(filter.open)
        .bind(filter.number.as_deref())
        .bind(filter.broker_id)
        .bind(filter.signed)
        .bind(filter.complete)
        .bind(filter.removed)
        .bind(filter.advance_balance)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ContractRow::into_contract)
        .collect::<Result<_, _>>()?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.contracts",
            filter_contracts!()
        ))
        .bind(company_id)
        .bind(kind)
        .bind(filter.partner_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(modality)
        .bind(filter.open)
        .bind(filter.number.as_deref())
        .bind(filter.broker_id)
        .bind(filter.signed)
        .bind(filter.complete)
        .bind(filter.removed)
        .bind(filter.advance_balance)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn totals(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContractTotals>, RepositoryError> {
        let kinds: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, kind
             FROM finance.contracts WHERE company_id = $1 AND id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let purchases: Vec<PricedTotals> = sqlx::query_as(
            "SELECT p.contract_id,
                    SUM(i.quantity)::bigint,
                    COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::bigint,
                    ROUND(SUM(i.quantity::numeric * i.price_per_sack)
                      FILTER (WHERE i.price_per_sack IS NOT NULL)
                      / NULLIF(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0))::bigint,
                    0::bigint,
                    COALESCE(SUM(i.value), 0)::bigint
             FROM finance.purchases p
             JOIN finance.purchase_items i ON i.purchase_id = p.id
             WHERE p.company_id = $1 AND p.contract_id = ANY($2)
               AND p.status NOT IN ('canceled', 'reverted')
             GROUP BY p.contract_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let sales: Vec<PricedTotals> = sqlx::query_as(
            "SELECT a.contract_id,
                    SUM(a.quantity)::bigint,
                    COALESCE(SUM(i.priced), 0)::bigint,
                    ROUND(SUM(i.amount) / NULLIF(SUM(i.priced), 0))::bigint,
                    COALESCE(SUM(i.unpriced), 0)::bigint,
                    COALESCE(SUM(i.value), 0)::bigint
             FROM finance.sale_allocations a
             JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
             LEFT JOIN LATERAL (
               SELECT SUM(quantity) FILTER (WHERE price_per_sack IS NOT NULL) AS priced,
                      SUM(quantity::numeric * price_per_sack)
                        FILTER (WHERE price_per_sack IS NOT NULL) AS amount,
                      SUM(quantity) FILTER (WHERE price_per_sack IS NULL) AS unpriced,
                      SUM(value) AS value
               FROM finance.sale_items
               WHERE allocation_id = a.id
             ) i ON true
             WHERE a.company_id = $1 AND a.contract_id = ANY($2) AND a.ended_at IS NULL
               AND s.status <> 'canceled'
               AND (s.status <> 'reverted' OR a.quantity < s.quantity)
             GROUP BY a.contract_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let fixations: Vec<(Uuid, i64, Option<i64>)> = sqlx::query_as(
            "SELECT contract_id, SUM(quantity)::bigint,
                    ROUND(SUM(quantity::numeric * price_per_sack) / NULLIF(SUM(quantity), 0))::bigint
             FROM finance.fixations
             WHERE company_id = $1 AND contract_id = ANY($2)
             GROUP BY contract_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let covered: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT c.id, COALESCE(SUM(l.quantity), 0)::bigint
             FROM unnest($2::uuid[]) AS c (id)
             LEFT JOIN finance.contract_links l
               ON l.company_id = $1
              AND (l.sale_contract_id = c.id OR l.purchase_contract_id = c.id)
             GROUP BY c.id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;

        let priced: HashMap<Uuid, PricedTotals> = purchases
            .into_iter()
            .chain(sales)
            .map(|totals| (totals.0, totals))
            .collect();
        let fixed: HashMap<Uuid, (i64, Option<i64>)> = fixations
            .into_iter()
            .map(|(id, quantity, price)| (id, (quantity, price)))
            .collect();
        let covered: HashMap<Uuid, i64> = covered.into_iter().collect();
        let mut totals = HashMap::new();
        for (id, kind) in kinds {
            let (_, delivered, priced_quantity, average_price, unpriced, delivered_value) =
                priced.get(&id).copied().unwrap_or((id, 0, 0, None, 0, 0));
            let (fixed_quantity, fixation_average_price) =
                fixed.get(&id).copied().unwrap_or((0, None));
            let is_purchase = kind == ContractKind::Purchase.as_str();
            totals.insert(
                id,
                ContractTotals {
                    delivered,
                    delivered_value,
                    priced_quantity,
                    average_price,
                    fixed: if is_purchase {
                        delivered
                    } else {
                        fixed_quantity
                    },
                    fixation_average_price: if is_purchase {
                        None
                    } else {
                        fixation_average_price
                    },
                    unpriced_delivered: unpriced,
                    covered: covered.get(&id).copied().unwrap_or(0),
                },
            );
        }
        Ok(totals)
    }

    async fn aggregate(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Result<Vec<ContractGroupTotals>, RepositoryError> {
        sqlx::query_as::<_, GroupRow>(aggregate_contracts!())
            .bind(company_id)
            .bind(filter.kind.map(|kind| kind.as_str()))
            .bind(filter.partner_id)
            .bind(filter.product_id)
            .bind(filter.harvest_id)
            .bind(filter.payment_modality.map(|modality| modality.as_str()))
            .bind(None::<bool>)
            .bind(filter.number.as_deref())
            .bind(filter.broker_id)
            .bind(filter.signed)
            .bind(filter.complete)
            .bind(false)
            .bind(filter.advance_balance)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(GroupRow::into_totals)
            .collect()
    }

    async fn tolerances(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Stamp, i64)>, RepositoryError> {
        let rows: Vec<(Uuid, chrono::DateTime<chrono::Utc>, Uuid, i64)> = sqlx::query_as(
            "SELECT id, tolerated_at, tolerated_by, tolerated_missing FROM finance.contracts
             WHERE company_id = $1 AND id = ANY($2) AND tolerated_at IS NOT NULL",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, at, by, missing)| (id, (Stamp { at, by }, missing)))
            .collect())
    }

    async fn tolerance_percents(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i32>, RepositoryError> {
        let rows: Vec<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, tolerance_hundredths FROM finance.contracts
             WHERE company_id = $1 AND id = ANY($2) AND tolerance_hundredths IS NOT NULL",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn advances(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<Vec<ContractAdvanceLine>, RepositoryError> {
        super::contract_advances::find(&self.pool, company_id, contract_ids, None).await
    }

    async fn advance(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        Ok(
            super::contract_advances::find(&self.pool, company_id, &[], Some(id))
                .await?
                .pop(),
        )
    }

    async fn advance_of_offset(
        &self,
        company_id: Uuid,
        offset_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT contract_advance_id FROM finance.contract_advance_moves
             WHERE company_id = $1 AND offset_id = $2",
        )
        .bind(company_id)
        .bind(offset_id)
        .fetch_optional(&self.pool)
        .await?;
        match id {
            Some(id) => self.advance(company_id, id).await,
            None => Ok(None),
        }
    }

    async fn advance_of_return(
        &self,
        company_id: Uuid,
        return_id: Uuid,
    ) -> Result<Option<ContractAdvanceLine>, RepositoryError> {
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT contract_advance_id FROM finance.contract_advance_moves
             WHERE company_id = $1 AND id = $2 AND transaction_id IS NOT NULL",
        )
        .bind(company_id)
        .bind(return_id)
        .fetch_optional(&self.pool)
        .await?;
        match id {
            Some(id) => self.advance(company_id, id).await,
            None => Ok(None),
        }
    }

    async fn advance_of_transaction(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<AdvanceEntry>, RepositoryError> {
        super::contract_advances::of_transaction(&self.pool, company_id, transaction_id).await
    }

    async fn load_watch(&self, company_id: Uuid) -> Result<Vec<LoadWatch>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64, Option<NaiveDate>, i64, i64)> = sqlx::query_as(
            "WITH open_contracts AS (
               SELECT id FROM finance.contracts
               WHERE company_id = $1 AND closed_at IS NULL AND deleted_at IS NULL
             ), loads AS (
               SELECT contract_id, purchased_on AS load_on, i.quantity
               FROM finance.purchases p
               JOIN finance.purchase_items i ON i.purchase_id = p.id
               WHERE p.company_id = $1 AND p.contract_id IN (SELECT id FROM open_contracts)
                 AND p.status NOT IN ('canceled', 'reverted')
               UNION ALL
               SELECT a.contract_id, (s.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date,
                      a.quantity
               FROM finance.sale_allocations a
               JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
               WHERE a.company_id = $1 AND a.ended_at IS NULL
                 AND a.contract_id IN (SELECT id FROM open_contracts)
                 AND s.status <> 'canceled'
                 AND (s.status <> 'reverted' OR a.quantity < s.quantity)
             )
             SELECT c.id,
                    COALESCE(SUM(l.quantity) - c.quantity, 0)::bigint,
                    COALESCE(SUM(l.quantity) FILTER (
                      WHERE l.load_on < c.delivery_from OR l.load_on > c.delivery_until), 0)::bigint,
                    MAX(l.load_on),
                    COALESCE(c.over_seen_grams, 0),
                    COALESCE(c.outside_seen_grams, 0)
             FROM finance.contracts c
             LEFT JOIN loads l ON l.contract_id = c.id
             WHERE c.company_id = $1 AND c.closed_at IS NULL AND c.deleted_at IS NULL
             GROUP BY c.id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(contract_id, over, outside, last_load, over_seen, outside_seen)| LoadWatch {
                    contract_id,
                    over,
                    outside,
                    last_load,
                    over_seen,
                    outside_seen,
                },
            )
            .collect())
    }

    async fn unseen_removals(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Removal>, RepositoryError> {
        type Row = (
            Uuid,
            String,
            Option<String>,
            Uuid,
            Option<Uuid>,
            Option<String>,
            DateTime<Utc>,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, kind, number, partner_id, removed_by, removal_reason, deleted_at
             FROM finance.contracts
             WHERE company_id = $1 AND deleted_at >= $2
               AND (removed_by IS NOT NULL OR removal_reason IS NOT NULL)
               AND removal_seen_at IS NULL
             ORDER BY deleted_at DESC",
        )
        .bind(company_id)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(
                |(contract_id, kind, number, partner_id, by, reason, removed_at)| {
                    Ok(Removal {
                        contract_id,
                        kind: kind.parse().map_err(corrupt)?,
                        number,
                        partner_id,
                        note: RemovalNote { by, reason },
                        removed_at,
                    })
                },
            )
            .collect()
    }

    async fn removal_notes(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, RemovalNote>, RepositoryError> {
        let rows: Vec<(Uuid, Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT id, removed_by, removal_reason FROM finance.contracts
             WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NOT NULL",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, by, reason)| (id, RemovalNote { by, reason }))
            .collect())
    }

    async fn sale_candidates(
        &self,
        company_id: Uuid,
        buyer_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Contract>, RepositoryError> {
        sqlx::query_as::<_, ContractRow>(concat!(
            select_contracts!(),
            " WHERE company_id = $1 AND deleted_at IS NULL AND kind = 'sale'
                AND closed_at IS NULL AND quantity IS NOT NULL
                AND product_id = $3 AND harvest_id = $4
                AND (partner_id = $2 OR EXISTS (
                  SELECT 1 FROM finance.contract_buyers cb
                  WHERE cb.contract_id = finance.contracts.id AND cb.company_id = $1
                    AND cb.partner_id = $2))
              ORDER BY delivery_from, created_at, id
              LIMIT $5"
        ))
        .bind(company_id)
        .bind(buyer_id)
        .bind(product_id)
        .bind(harvest_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ContractRow::into_contract)
        .collect()
    }

    async fn people(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT p.id FROM finance.contracts c
             CROSS JOIN LATERAL (
               SELECT c.partner_id AS id
               UNION ALL
               SELECT unnest(c.former_partner_ids)
               UNION ALL
               SELECT b.partner_id FROM finance.contract_buyers b WHERE b.contract_id = c.id
               UNION ALL
               SELECT k.broker_id FROM finance.brokerages k WHERE k.contract_id = c.id
             ) p
             WHERE c.company_id = $1 AND c.id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.purchases
               WHERE company_id = $1 AND contract_id = $2
                 AND status NOT IN ('canceled', 'reverted'))
             OR EXISTS (
               SELECT 1 FROM finance.sale_allocations a
               JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
               WHERE a.company_id = $1 AND a.contract_id = $2 AND a.ended_at IS NULL
                 AND s.status <> 'canceled'
                 AND (s.status <> 'reverted' OR a.quantity < s.quantity))
             OR EXISTS (
               SELECT 1 FROM finance.fixations WHERE company_id = $1 AND contract_id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn sale_buyers(&self, company_id: Uuid, id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT s.buyer_id FROM finance.sale_allocations a
             JOIN finance.sales s ON s.id = a.sale_id AND s.company_id = a.company_id
             WHERE a.company_id = $1 AND a.contract_id = $2 AND a.ended_at IS NULL
               AND s.status <> 'canceled' AND s.buyer_id IS NOT NULL
             ORDER BY s.buyer_id",
        )
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        highest_sequence(&mut conn, company_id, kind, year).await
    }

    async fn number_taken(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.contracts
               WHERE company_id = $1 AND kind = $2 AND lower(number) = lower($3)
                 AND deleted_at IS NULL AND ($4::uuid IS NULL OR id <> $4))",
        )
        .bind(company_id)
        .bind(kind.as_str())
        .bind(number.as_str())
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }
}
