use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::purchase_repository::{
    GrainPurchases, PurchaseFilter, PurchaseRepository,
};
use crate::enterprise::entities::purchase::{
    LousaReference, OverContract, Purchase, PurchaseItem, PurchaseNote, PurchaseRecord,
    PurchaseWithholding, SpotPrice, WithheldPart,
};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::producer_grain::ProducerGrain;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

macro_rules! select_purchases {
    () => {
        "SELECT p.id, p.company_id, p.producer_id, p.product_id, p.quantity, p.purchased_on,
                p.purchased_at, p.harvest_id, p.contract_id, p.status, p.stock_movement_id, p.rejection_code,
                p.producer_note, p.withholding_reason,
                p.version, p.created_at,
                COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
                  AS competence,
                COALESCE(p.competence_source, 'purchased_on') AS competence_source,
                p.competence_pending, p.competence_pending_reason, p.competence_warnings,
                sp.board_price_id AS spot_board_price_id, sp.board_price AS spot_board_price,
                sp.premium AS spot_premium,
                lr.board_price_id AS lousa_board_price_id, lr.board_price AS lousa_board_price,
                oc.contract_price_per_sack AS over_contract_price, oc.quantity AS over_quantity,
                oc.price_per_sack AS over_price_per_sack, oc.value AS over_value,
                fn.invoice_id AS note_invoice_id, fn.number AS note_number,
                i.quantity AS item_quantity, i.price_per_sack AS item_price_per_sack,
                i.board_price_id AS item_board_price_id, i.value AS item_value
         FROM finance.purchases p
         JOIN finance.purchase_items i ON i.purchase_id = p.id AND i.line = 1
         LEFT JOIN finance.purchase_spot_prices sp ON sp.purchase_id = p.id
         LEFT JOIN finance.purchase_lousa_references lr ON lr.purchase_id = p.id
         LEFT JOIN finance.purchase_over_contracts oc ON oc.purchase_id = p.id
         LEFT JOIN finance.purchase_fiscal_notes fn ON fn.purchase_id = p.id"
    };
}

macro_rules! filter_purchases {
    () => {
        " WHERE p.company_id = $1
            AND ($2::uuid IS NULL OR p.producer_id = $2)
            AND ($3::uuid IS NULL OR p.product_id = $3)
            AND ($4::uuid IS NULL OR p.harvest_id = $4)
            AND ($5::text IS NULL OR p.status = $5)
            AND ($6::date IS NULL OR p.purchased_on >= $6)
            AND ($7::date IS NULL OR p.purchased_on <= $7)
            AND ($8::uuid IS NULL OR p.contract_id = $8)"
    };
}

#[derive(sqlx::FromRow)]
struct PurchaseRow {
    id: Uuid,
    company_id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    purchased_at: Option<DateTime<Utc>>,
    harvest_id: Option<Uuid>,
    contract_id: Option<Uuid>,
    status: String,
    stock_movement_id: Option<Uuid>,
    rejection_code: Option<String>,
    producer_note: Option<String>,
    withholding_reason: Option<String>,
    version: i64,
    created_at: DateTime<Utc>,
    competence: NaiveDate,
    competence_source: String,
    competence_pending: Option<NaiveDate>,
    competence_pending_reason: Option<String>,
    competence_warnings: serde_json::Value,
    spot_board_price_id: Option<Uuid>,
    spot_board_price: Option<i64>,
    spot_premium: Option<i64>,
    lousa_board_price_id: Option<Uuid>,
    lousa_board_price: Option<i64>,
    over_contract_price: Option<i64>,
    over_quantity: Option<i64>,
    over_price_per_sack: Option<i64>,
    over_value: Option<i64>,
    note_invoice_id: Option<Uuid>,
    note_number: Option<String>,
    item_quantity: i64,
    item_price_per_sack: Option<i64>,
    item_board_price_id: Option<Uuid>,
    item_value: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct WithholdingRow {
    purchase_id: Uuid,
    tax_id: Uuid,
    name: String,
    rate: i32,
    amount: Option<i64>,
    status: String,
    guide_title_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct PartRow {
    purchase_id: Uuid,
    tax_id: Uuid,
    guide_title_id: Uuid,
    amount: i64,
}

async fn assemble(pool: &PgPool, rows: Vec<PurchaseRow>) -> Result<Vec<Purchase>, RepositoryError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut withholdings: HashMap<Uuid, Vec<PurchaseWithholding>> = HashMap::new();
    if !ids.is_empty() {
        let mut parts: HashMap<(Uuid, Uuid), Vec<WithheldPart>> = HashMap::new();
        for row in sqlx::query_as::<_, PartRow>(
            "SELECT purchase_id, tax_id, guide_title_id, amount
             FROM finance.purchase_withholding_parts
             WHERE purchase_id = ANY($1)
             ORDER BY purchase_id, tax_id, guide_title_id",
        )
        .bind(&ids)
        .fetch_all(pool)
        .await?
        {
            parts
                .entry((row.purchase_id, row.tax_id))
                .or_default()
                .push(WithheldPart {
                    guide_title_id: row.guide_title_id,
                    amount: row.amount,
                });
        }
        for row in sqlx::query_as::<_, WithholdingRow>(
            "SELECT purchase_id, tax_id, name, rate, amount, status, guide_title_id
             FROM finance.purchase_withholdings
             WHERE purchase_id = ANY($1)
             ORDER BY purchase_id, name, tax_id",
        )
        .bind(&ids)
        .fetch_all(pool)
        .await?
        {
            withholdings.entry(row.purchase_id).or_default().push(
                PurchaseWithholding::restore(
                    row.tax_id,
                    &row.name,
                    WithholdingRate::new(row.rate).map_err(corrupt)?,
                    row.amount,
                    row.status.parse::<WithholdingStatus>().map_err(corrupt)?,
                )
                .map_err(corrupt)?
                .on_guide(row.guide_title_id)
                .with_parts(
                    parts
                        .remove(&(row.purchase_id, row.tax_id))
                        .unwrap_or_default(),
                ),
            );
        }
    }
    rows.into_iter()
        .map(|row| {
            let taken = withholdings.remove(&row.id).unwrap_or_default();
            row.into_purchase(taken)
        })
        .collect()
}

impl PurchaseRow {
    fn into_purchase(
        self,
        withholdings: Vec<PurchaseWithholding>,
    ) -> Result<Purchase, RepositoryError> {
        let spot_price = match (
            self.spot_board_price_id,
            self.spot_board_price,
            self.spot_premium,
        ) {
            (Some(id), Some(price), Some(premium)) => {
                Some(SpotPrice::new(id, price, premium).map_err(corrupt)?)
            }
            _ => None,
        };
        let lousa_reference = self.lousa_board_price_id.zip(self.lousa_board_price).map(
            |(board_price_id, board_price)| LousaReference {
                board_price_id,
                board_price,
            },
        );
        let over_contract = match (
            self.over_contract_price,
            self.over_quantity,
            self.over_price_per_sack,
            self.over_value,
        ) {
            (Some(contract_price_per_sack), Some(quantity), Some(price_per_sack), Some(value)) => {
                Some(OverContract {
                    contract_price_per_sack,
                    quantity,
                    price_per_sack,
                    value,
                })
            }
            _ => None,
        };
        let fiscal_note = self
            .note_invoice_id
            .zip(self.note_number)
            .map(|(invoice_id, number)| PurchaseNote { invoice_id, number });
        Purchase::restore(PurchaseRecord {
            id: self.id,
            company_id: self.company_id,
            producer_id: self.producer_id,
            product_id: self.product_id,
            quantity: self.quantity,
            purchased_on: self.purchased_on,
            purchased_at: self.purchased_at,
            harvest_id: self.harvest_id,
            spot_price,
            contract_id: self.contract_id,
            item: PurchaseItem::restore(
                self.item_quantity,
                self.item_price_per_sack,
                self.item_board_price_id,
                self.item_value,
            )
            .map_err(corrupt)?,
            producer_note: self
                .producer_note
                .map(|note| note.parse::<ProducerNote>())
                .transpose()
                .map_err(corrupt)?,
            withholdings,
            withholding_reason: self.withholding_reason,
            status: self.status.parse::<CommercialStatus>().map_err(corrupt)?,
            stock_movement_id: self.stock_movement_id,
            rejection_code: self.rejection_code,
            competence: super::competence::competence_of(
                self.competence,
                &self.competence_source,
                self.competence_pending,
                self.competence_pending_reason.as_deref(),
                &self.competence_warnings,
            )?,
            version: self.version,
            created_at: self.created_at,
        })
        .map(|purchase| {
            purchase
                .with_lousa_reference(lousa_reference)
                .with_over_contract(over_contract)
                .with_fiscal_note(fiscal_note)
        })
        .map_err(corrupt)
    }
}

pub struct PgPurchaseRepository {
    pool: PgPool,
}

impl PgPurchaseRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurchaseRepository for PgPurchaseRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Purchase>, RepositoryError> {
        let rows = sqlx::query_as::<_, PurchaseRow>(concat!(
            select_purchases!(),
            " WHERE p.company_id = $1 AND p.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(assemble(&self.pool, rows).await?.into_iter().next())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Purchase>, RepositoryError> {
        let rows = sqlx::query_as::<_, PurchaseRow>(concat!(
            select_purchases!(),
            " WHERE p.company_id = $1 AND p.id = ANY($2) ORDER BY p.id"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        assemble(&self.pool, rows).await
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Purchase>, RepositoryError> {
        let rows = sqlx::query_as::<_, PurchaseRow>(concat!(
            select_purchases!(),
            " WHERE p.company_id = $1 AND p.contract_id = $2
              ORDER BY p.purchased_on, p.created_at, p.id"
        ))
        .bind(company_id)
        .bind(contract_id)
        .fetch_all(&self.pool)
        .await?;
        assemble(&self.pool, rows).await
    }

    async fn of_grain(&self, grain: &ProducerGrain) -> Result<GrainPurchases, RepositoryError> {
        let rows: Vec<(Uuid, i64, bool)> = sqlx::query_as(
            "SELECT id, quantity,
                    stock_movement_id IS NULL AND status NOT IN ('canceled', 'reverted')
             FROM finance.purchases
             WHERE company_id = $1 AND producer_id = $2 AND product_id = $3
               AND harvest_id IS NOT DISTINCT FROM $4",
        )
        .bind(grain.company_id)
        .bind(grain.producer_id)
        .bind(grain.product_id)
        .bind(grain.harvest_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(GrainPurchases {
            count: rows.len() as i64,
            waiting: rows
                .into_iter()
                .filter(|(_, _, waiting)| *waiting)
                .map(|(id, quantity, _)| (id, quantity))
                .collect(),
        })
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseFilter,
        page: &PageRequest,
    ) -> Result<Page<Purchase>, RepositoryError> {
        let status = filter.status.map(|status| status.as_str());
        let rows = sqlx::query_as::<_, PurchaseRow>(concat!(
            select_purchases!(),
            filter_purchases!(),
            " ORDER BY p.purchased_on DESC, p.created_at DESC, p.id DESC LIMIT $9 OFFSET $10"
        ))
        .bind(company_id)
        .bind(filter.producer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.contract_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = assemble(&self.pool, rows).await?;
        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM finance.purchases p",
            filter_purchases!()
        ))
        .bind(company_id)
        .bind(filter.producer_id)
        .bind(filter.product_id)
        .bind(filter.harvest_id)
        .bind(status)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.contract_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }
}
