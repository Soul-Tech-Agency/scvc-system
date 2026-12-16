use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::RepositoryError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::queries::balance::{
    BalanceKey, GrainBalanceSummary, PartnerBalanceSummary,
};
use crate::application::queries::harvest::HarvestSummary;
use crate::application::queries::product::ProductSummary;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::infra::database::harvest_repository::PgHarvestRepository;
use crate::infra::database::product_repository::PgProductRepository;

pub async fn find_products(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ProductSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT id, name, category, subcategory, unit FROM inventory.products
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(id, name, category, subcategory, unit)| ProductSummary {
            id,
            name,
            category,
            subcategory,
            unit,
        })
        .collect())
}

pub async fn find_harvests(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, Option<String>, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT id, name, crop, season, starts_on, ends_on FROM inventory.harvests
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, name, crop, season, starts_on, ends_on)| HarvestSummary {
                id,
                name,
                crop,
                season,
                starts_on,
                ends_on,
            },
        )
        .collect())
}

pub async fn find_entry_harvest_at(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    at: DateTime<Utc>,
) -> Result<Option<Option<Uuid>>, RepositoryError> {
    let Some(product) = PgProductRepository::new(pool.clone())
        .find_by_id(company_id, product_id)
        .await?
    else {
        return Ok(None);
    };
    let Some(crop) = product.category().grain_crop() else {
        return Ok(Some(None));
    };
    let date = at.min(Utc::now()).with_timezone(&Sao_Paulo).date_naive();
    let harvests = PgHarvestRepository::new(pool.clone())
        .of_crop(company_id, crop)
        .await?;
    Ok(Some(
        harvests
            .iter()
            .find(|harvest| harvest.contains(date))
            .map(|harvest| harvest.id()),
    ))
}

pub async fn find_balances(
    pool: &PgPool,
    company_id: Uuid,
    keys: &[BalanceKey],
) -> Result<HashMap<BalanceKey, i64>, RepositoryError> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let products: Vec<Uuid> = keys.iter().map(|key| key.product_id).collect();
    let owners: Vec<Option<Uuid>> = keys.iter().map(|key| key.owner_id).collect();
    let harvests: Vec<Option<Uuid>> = keys.iter().map(|key| key.harvest_id).collect();
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT k.product_id, k.owner_id, k.harvest_id, COALESCE(b.quantity, 0)
         FROM UNNEST($2::uuid[], $3::uuid[], $4::uuid[]) AS k (product_id, owner_id, harvest_id)
         LEFT JOIN inventory.stock_balances b
           ON b.company_id = $1 AND b.product_id = k.product_id
          AND b.owner_id IS NOT DISTINCT FROM k.owner_id
          AND b.harvest_id IS NOT DISTINCT FROM k.harvest_id",
    )
    .bind(company_id)
    .bind(&products)
    .bind(&owners)
    .bind(&harvests)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(product_id, owner_id, harvest_id, quantity)| {
            (
                BalanceKey {
                    product_id,
                    owner_id,
                    harvest_id,
                },
                quantity,
            )
        })
        .collect())
}

pub async fn find_grain_balances(
    pool: &PgPool,
    company_id: Uuid,
    harvest_id: Option<Uuid>,
) -> Result<Vec<GrainBalanceSummary>, RepositoryError> {
    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT b.product_id, b.owner_id, b.harvest_id, b.quantity
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1 AND p.category = 'grain' AND b.quantity <> 0
           AND ($2::uuid IS NULL OR b.harvest_id = $2)
         ORDER BY b.product_id, b.harvest_id NULLS LAST, b.owner_id NULLS FIRST",
    )
    .bind(company_id)
    .bind(harvest_id)
    .fetch_all(pool)
    .await?;

    Ok(grain_balance_summaries(rows))
}

pub async fn find_negative_partner_balances(
    pool: &PgPool,
    company_id: Uuid,
    owner_ids: Option<&[Uuid]>,
) -> Result<Vec<PartnerBalanceSummary>, RepositoryError> {
    if owner_ids.is_some_and(<[Uuid]>::is_empty) {
        return Ok(Vec::new());
    }
    let rows: Vec<(Uuid, String, Uuid, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT b.product_id, p.category, b.owner_id, b.harvest_id, b.quantity
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1 AND b.quantity < 0 AND b.owner_id IS NOT NULL
           AND ($2::uuid[] IS NULL OR b.owner_id = ANY($2))
         ORDER BY b.product_id, b.harvest_id NULLS LAST, b.owner_id",
    )
    .bind(company_id)
    .bind(owner_ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(product_id, category, owner_id, harvest_id, quantity)| PartnerBalanceSummary {
                product_id,
                category,
                owner_id,
                harvest_id,
                quantity,
            },
        )
        .collect())
}

pub async fn find_negative_grain_balances(
    pool: &PgPool,
    company_id: Uuid,
    owner_ids: &[Uuid],
) -> Result<Vec<GrainBalanceSummary>, RepositoryError> {
    Ok(
        find_negative_partner_balances(pool, company_id, Some(owner_ids))
            .await?
            .into_iter()
            .filter(|balance| balance.category == "grain")
            .map(|balance| GrainBalanceSummary {
                product_id: balance.product_id,
                owner_id: Some(balance.owner_id),
                harvest_id: balance.harvest_id,
                quantity: balance.quantity,
            })
            .collect(),
    )
}

fn grain_balance_summaries(
    rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>, i64)>,
) -> Vec<GrainBalanceSummary> {
    rows.into_iter()
        .map(
            |(product_id, owner_id, harvest_id, quantity)| GrainBalanceSummary {
                product_id,
                owner_id,
                harvest_id,
                quantity,
            },
        )
        .collect()
}
