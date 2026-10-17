use std::collections::HashMap;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, write_error};
use crate::application::repositories::traits::quality_standard_repository::QualityStandardRepository;
use crate::enterprise::entities::quality_standard::{
    ContractQuality, QualityItemDraft, QualityItems, QualityStandard,
};
use crate::enterprise::value_objects::quality_limit::QualityLimitParts;

#[derive(sqlx::FromRow)]
struct ItemRow {
    owner_id: Uuid,
    name: String,
    limit_kind: String,
    max_value: Option<Decimal>,
    unit: Option<String>,
    allowed: Option<bool>,
    text: Option<String>,
}

fn assemble(rows: &[ItemRow]) -> Result<HashMap<Uuid, QualityItems>, RepositoryError> {
    let mut grouped: Vec<(Uuid, Vec<QualityItemDraft<'_>>)> = Vec::new();
    for row in rows {
        let draft = QualityItemDraft {
            name: &row.name,
            limit: QualityLimitParts {
                kind: &row.limit_kind,
                value: row.max_value,
                unit: row.unit.as_deref(),
                allowed: row.allowed,
                text: row.text.as_deref(),
            },
        };
        match grouped.last_mut() {
            Some((owner_id, drafts)) if *owner_id == row.owner_id => drafts.push(draft),
            _ => grouped.push((row.owner_id, vec![draft])),
        }
    }
    grouped
        .into_iter()
        .map(|(owner_id, drafts)| {
            QualityItems::new("items", &drafts)
                .map(|items| (owner_id, items))
                .map_err(corrupt)
        })
        .collect()
}

struct ItemColumns {
    positions: Vec<i16>,
    names: Vec<String>,
    kinds: Vec<&'static str>,
    values: Vec<Option<Decimal>>,
    units: Vec<Option<&'static str>>,
    allowed: Vec<Option<bool>>,
    texts: Vec<Option<String>>,
}

impl ItemColumns {
    fn of(items: &QualityItems) -> Self {
        let items = items.items();
        Self {
            positions: items.iter().map(|item| item.position()).collect(),
            names: items.iter().map(|item| item.name().to_string()).collect(),
            kinds: items
                .iter()
                .map(|item| item.limit().kind().as_str())
                .collect(),
            values: items.iter().map(|item| item.limit().max_value()).collect(),
            units: items
                .iter()
                .map(|item| item.limit().unit().map(|unit| unit.as_str()))
                .collect(),
            allowed: items.iter().map(|item| item.limit().allowed()).collect(),
            texts: items
                .iter()
                .map(|item| item.limit().text().map(str::to_string))
                .collect(),
        }
    }
}

pub async fn write_standard(
    conn: &mut PgConnection,
    standard: &QualityStandard,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM finance.quality_standard_items WHERE company_id = $1 AND product_id = $2",
    )
    .bind(standard.company_id())
    .bind(standard.product_id())
    .execute(&mut *conn)
    .await?;
    if standard.is_removed() {
        return Ok(());
    }
    let columns = ItemColumns::of(standard.items());
    sqlx::query(
        "INSERT INTO finance.quality_standard_items
           (company_id, product_id, position, name, limit_kind, max_value, unit, allowed, text)
         SELECT $1, $2, item.*
         FROM UNNEST($3::smallint[], $4::text[], $5::text[], $6::numeric[], $7::text[],
                     $8::boolean[], $9::text[]) AS item",
    )
    .bind(standard.company_id())
    .bind(standard.product_id())
    .bind(columns.positions)
    .bind(columns.names)
    .bind(columns.kinds)
    .bind(columns.values)
    .bind(columns.units)
    .bind(columns.allowed)
    .bind(columns.texts)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

pub async fn write_contract_quality(
    conn: &mut PgConnection,
    quality: &ContractQuality,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM finance.contract_quality_items WHERE contract_id = $1 AND company_id = $2",
    )
    .bind(quality.contract_id())
    .bind(quality.company_id())
    .execute(&mut *conn)
    .await?;
    if quality.items().is_empty() {
        return Ok(());
    }
    let columns = ItemColumns::of(quality.items());
    sqlx::query(
        "INSERT INTO finance.contract_quality_items
           (contract_id, company_id, position, name, limit_kind, max_value, unit, allowed, text)
         SELECT $1, $2, item.*
         FROM UNNEST($3::smallint[], $4::text[], $5::text[], $6::numeric[], $7::text[],
                     $8::boolean[], $9::text[]) AS item",
    )
    .bind(quality.contract_id())
    .bind(quality.company_id())
    .bind(columns.positions)
    .bind(columns.names)
    .bind(columns.kinds)
    .bind(columns.values)
    .bind(columns.units)
    .bind(columns.allowed)
    .bind(columns.texts)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

pub struct PgQualityStandardRepository {
    pool: PgPool,
}

impl PgQualityStandardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl QualityStandardRepository for PgQualityStandardRepository {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<QualityStandard>, RepositoryError> {
        Ok(self
            .list(company_id, Some(product_id))
            .await?
            .into_iter()
            .next())
    }

    async fn list(
        &self,
        company_id: Uuid,
        product_id: Option<Uuid>,
    ) -> Result<Vec<QualityStandard>, RepositoryError> {
        let rows: Vec<ItemRow> = sqlx::query_as(
            "SELECT product_id AS owner_id, name, limit_kind, max_value, unit, allowed, text
             FROM finance.quality_standard_items
             WHERE company_id = $1 AND ($2::uuid IS NULL OR product_id = $2)
             ORDER BY product_id, position",
        )
        .bind(company_id)
        .bind(product_id)
        .fetch_all(&self.pool)
        .await?;
        let mut standards: Vec<QualityStandard> = assemble(&rows)?
            .into_iter()
            .map(|(product_id, items)| QualityStandard::new(company_id, product_id, items))
            .collect();
        standards.sort_by_key(QualityStandard::product_id);
        Ok(standards)
    }

    async fn of_contracts(
        &self,
        company_id: Uuid,
        contract_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, QualityItems>, RepositoryError> {
        if contract_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows: Vec<ItemRow> = sqlx::query_as(
            "SELECT contract_id AS owner_id, name, limit_kind, max_value, unit, allowed, text
             FROM finance.contract_quality_items
             WHERE company_id = $1 AND contract_id = ANY($2)
             ORDER BY contract_id, position",
        )
        .bind(company_id)
        .bind(contract_ids)
        .fetch_all(&self.pool)
        .await?;
        assemble(&rows)
    }
}
