use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::contract_repository::{
    ContractFilter, ContractRepository, ContractTotals,
};
use crate::enterprise::entities::contract::{Contract, ContractRecord};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

macro_rules! select_contracts {
    () => {
        "SELECT id, company_id, kind, number, partner_id, product_id, harvest_id, quantity,
                pricing, price_per_sack, premium, payment_modality, payment_term_days,
                payment_due_on, delivery_from, delivery_until, notes, closed_at, version,
                created_at, deleted_at,
                ARRAY(SELECT b.input_purchase_id FROM finance.barter_purchases b
                      WHERE b.contract_id = finance.contracts.id
                      ORDER BY b.input_purchase_id) AS barter_purchase_ids
         FROM finance.contracts"
    };
}

macro_rules! filter_contracts {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::text IS NULL OR kind = $2)
            AND ($3::uuid IS NULL OR partner_id = $3)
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
              WHERE a.contract_id = finance.contracts.id AND a.removed_at IS NULL) = $10)"
    };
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
    quantity: i64,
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
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    barter_purchase_ids: Vec<Uuid>,
}

impl ContractRow {
    fn into_contract(self) -> Result<Contract, RepositoryError> {
        Contract::restore(ContractRecord {
            id: self.id,
            company_id: self.company_id,
            kind: self.kind.parse::<ContractKind>().map_err(corrupt)?,
            number: self.number,
            partner_id: self.partner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            quantity: self.quantity,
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
            barter_purchase_ids: self.barter_purchase_ids,
            version: self.version,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

type PricedTotals = (Uuid, i64, i64, Option<i64>, i64);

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
            " ORDER BY created_at DESC, id DESC LIMIT $11 OFFSET $12"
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
            "SELECT id, kind FROM finance.contracts WHERE company_id = $1 AND id = ANY($2)",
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
                    0::bigint
             FROM finance.purchases p
             JOIN finance.purchase_items i ON i.purchase_id = p.id
             WHERE p.company_id = $1 AND p.contract_id = ANY($2) AND p.status <> 'canceled'
             GROUP BY p.contract_id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let sales: Vec<PricedTotals> = sqlx::query_as(
            "SELECT s.contract_id,
                    SUM(i.quantity)::bigint,
                    COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::bigint,
                    ROUND(SUM(i.quantity::numeric * i.price_per_sack)
                      FILTER (WHERE i.price_per_sack IS NOT NULL)
                      / NULLIF(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0))::bigint,
                    COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)::bigint
             FROM finance.sales s
             JOIN finance.sale_items i ON i.sale_id = s.id
             WHERE s.company_id = $1 AND s.contract_id = ANY($2) AND s.status <> 'canceled'
             GROUP BY s.contract_id",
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
            let (_, delivered, priced_quantity, average_price, unpriced) =
                priced.get(&id).copied().unwrap_or((id, 0, 0, None, 0));
            let (fixed_quantity, fixation_average_price) =
                fixed.get(&id).copied().unwrap_or((0, None));
            let is_purchase = kind == ContractKind::Purchase.as_str();
            totals.insert(
                id,
                ContractTotals {
                    delivered,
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

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.purchases
               WHERE company_id = $1 AND contract_id = $2 AND status <> 'canceled')
             OR EXISTS (
               SELECT 1 FROM finance.sales
               WHERE company_id = $1 AND contract_id = $2 AND status <> 'canceled')
             OR EXISTS (
               SELECT 1 FROM finance.fixations WHERE company_id = $1 AND contract_id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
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
