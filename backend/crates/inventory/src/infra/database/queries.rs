use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::RepositoryError;
use shared_kernel::text::normalize_for_search;
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use crate::application::queries::balance::{
    BalanceKey, GrainBalanceSummary, PartnerBalanceSummary,
};
use crate::application::queries::harvest::HarvestSummary;
use crate::application::queries::manual_exit::ManualExitSummary;
use crate::application::queries::product::{ProductSummary, RecordedProduct};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::infra::database::dashboard_queries::{ProductRow, product_summary};
use crate::infra::database::harvest_repository::PgHarvestRepository;
use crate::infra::database::product_repository::PgProductRepository;

pub async fn find_products(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ProductSummary>, RepositoryError> {
    let rows: Vec<ProductRow> = sqlx::query_as(
        "SELECT id, name, category, subcategory, unit, package_grams FROM inventory.products
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(executor)
    .await?;

    Ok(rows.into_iter().map(product_summary).collect())
}

type RecordedProductRow = (
    Uuid,
    String,
    String,
    Option<String>,
    String,
    Option<i64>,
    bool,
);

/// `find_products` with the removed ones; one deleted for good is in neither.
pub async fn find_recorded_products(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<RecordedProduct>, RepositoryError> {
    let rows: Vec<RecordedProductRow> = sqlx::query_as(
        "SELECT id, name, category, subcategory, unit, package_grams, deleted_at IS NOT NULL
         FROM inventory.products
         WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(executor)
    .await?;

    Ok(rows
        .into_iter()
        .map(
            |(id, name, category, subcategory, unit, package_grams, removed)| RecordedProduct {
                product: product_summary((id, name, category, subcategory, unit, package_grams)),
                removed,
            },
        )
        .collect())
}

pub async fn find_harvests(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, Option<String>, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT id, name, crop, season, starts_on, ends_on FROM inventory.harvests
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(executor)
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

pub async fn find_harvests_on(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    product_id: Uuid,
    on: NaiveDate,
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    let rows: Vec<(Uuid, String, String, Option<String>, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT h.id, h.name, h.crop, h.season, h.starts_on, h.ends_on
         FROM inventory.products p
         JOIN inventory.harvests h ON h.company_id = p.company_id AND h.crop = p.subcategory
         WHERE p.company_id = $1 AND p.id = $2 AND p.category = 'grain'
           AND h.deleted_at IS NULL AND h.starts_on <= $3 AND h.ends_on >= $3
         ORDER BY h.starts_on DESC, h.id DESC",
    )
    .bind(company_id)
    .bind(product_id)
    .bind(on)
    .fetch_all(executor)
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

pub async fn search_product_ids(
    pool: &PgPool,
    company_id: Uuid,
    term: &str,
    limit: u32,
) -> Result<Vec<Uuid>, RepositoryError> {
    let term = normalize_for_search(term);
    if term.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM inventory.products
         WHERE company_id = $1 AND normalized_name LIKE $2 ESCAPE '\\'
         ORDER BY normalized_name, id
         LIMIT $3",
    )
    .bind(company_id)
    .bind(contains_pattern(&term))
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(ids)
}

fn contains_pattern(term: &str) -> String {
    let escaped = term
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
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

/// The balance each of these movements moved (the first one, in a transfer), by movement.
pub async fn find_moved_balances(
    pool: &PgPool,
    company_id: Uuid,
    movement_ids: &[Uuid],
) -> Result<HashMap<Uuid, BalanceKey>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT movement_id, product_id, owner_id, harvest_id
         FROM inventory.movement_lines
         WHERE company_id = $1 AND movement_id = ANY($2) AND line = 1",
    )
    .bind(company_id)
    .bind(movement_ids)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(movement_id, product_id, owner_id, harvest_id)| {
            (
                movement_id,
                BalanceKey {
                    product_id,
                    owner_id,
                    harvest_id,
                },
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

macro_rules! select_manual_exits {
    () => {
        "SELECT m.id, l.product_id, m.counterparty_id, m.occurred_at, -l.quantity AS quantity
         FROM inventory.movements m
         JOIN inventory.movement_lines l ON l.movement_id = m.id
         WHERE m.company_id = $1 AND l.company_id = $1
           AND m.kind = 'exit' AND m.origin = 'manual' AND l.owner_id IS NULL
           AND NOT EXISTS (
             SELECT 1 FROM inventory.movements r
             WHERE r.origin = 'reversal' AND r.origin_id = m.id)"
    };
}

type ManualExitRow = (Uuid, Uuid, Option<Uuid>, DateTime<Utc>, i64);

fn manual_exit(row: ManualExitRow) -> ManualExitSummary {
    let (id, product_id, counterparty_id, occurred_at, quantity) = row;
    ManualExitSummary {
        id,
        product_id,
        counterparty_id,
        occurred_at,
        quantity,
    }
}

/// The company's own manual exits of a product, not reversed, the nearest to
/// `near` first.
pub async fn find_manual_exits(
    pool: &PgPool,
    company_id: Uuid,
    product_id: Uuid,
    near: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<ManualExitSummary>, RepositoryError> {
    let rows: Vec<ManualExitRow> = sqlx::query_as(concat!(
        select_manual_exits!(),
        " AND l.product_id = $2
          ORDER BY abs(extract(epoch FROM m.occurred_at - $3)), m.id
          LIMIT $4"
    ))
    .bind(company_id)
    .bind(product_id)
    .bind(near)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(manual_exit).collect())
}

/// Those of `ids` that are the company's own manual exits, not reversed.
pub async fn find_manual_exits_by_ids(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ManualExitSummary>, RepositoryError> {
    let rows: Vec<ManualExitRow> =
        sqlx::query_as(concat!(select_manual_exits!(), " AND m.id = ANY($2)"))
            .bind(company_id)
            .bind(ids)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(manual_exit).collect())
}

/// #150 AC-10: holds the exit until the end of the caller's transaction, so it
/// is not reversed meanwhile, then reads it; `None` when it can't cover a
/// ticket. Call it inside a READ COMMITTED transaction.
pub async fn hold_manual_exit(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<ManualExitSummary>, RepositoryError> {
    lock_manual_exit(conn, id).await?;
    let row: Option<ManualExitRow> =
        sqlx::query_as(concat!(select_manual_exits!(), " AND m.id = $2"))
            .bind(company_id)
            .bind(id)
            .fetch_optional(conn)
            .await?;
    Ok(row.map(manual_exit))
}

/// The lock a reversal of a manual exit and the mark that names it both take
/// first, in a statement of its own, so the next one sees what the other saved.
pub(super) async fn lock_manual_exit(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('manual-exit:' || $1::text, 0))")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn has_partner_balance(
    pool: &PgPool,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM inventory.stock_balances
                        WHERE company_id = $1 AND owner_id = $2 AND quantity <> 0)",
    )
    .bind(company_id)
    .bind(partner_id)
    .fetch_one(pool)
    .await?)
}

/// The cents of the harvest's costs (`GET /harvests/{id}/costs`) that no field application spent.
pub async fn find_used_outside_fields(
    pool: &PgPool,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT LEAST(GREATEST(COALESCE(-sum(l.cost), 0), -9223372036854775808),
                      9223372036854775807)::bigint
         FROM inventory.movement_lines l
         JOIN inventory.movements m ON m.id = l.movement_id
         LEFT JOIN inventory.movements o ON m.origin = 'reversal' AND o.id = m.origin_id
         LEFT JOIN inventory.products p ON p.id = l.product_id
         WHERE l.company_id = $1
           AND (m.used_in_harvest_id = $2 OR o.used_in_harvest_id = $2)
           AND COALESCE(o.origin, m.origin) <> 'field_application'
           AND p.category IS DISTINCT FROM 'grain'",
    )
    .bind(company_id)
    .bind(harvest_id)
    .fetch_one(pool)
    .await?)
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

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{date, diesel, harvest, soybean};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::harvest_season::HarvestSeason;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::infra::database::company_negative_tests::{movement, settled};
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate};

    fn named(company_id: Uuid, name: &str) -> Product {
        Product::new(
            company_id,
            name,
            ProductCategory::Grain(Crop::Soybean),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    async fn register_products(pool: &PgPool, products: &[&Product]) {
        let repository = PgProductRepository::new(pool.clone());
        for product in products {
            repository
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_tells_the_balance_it_moved_only_to_its_company(pool: PgPool) {
        migrate(&pool).await;
        let product = soybean(Uuid::now_v7());
        register_products(&pool, &[&product]).await;
        let repository = PgMovementRepository::with_open_months(pool.clone());
        let owners = [None, Some(Uuid::now_v7())];
        let mut expected = HashMap::new();
        for owner_id in owners {
            let lines = [(owner_id, None, 500)];
            let entry = movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                &product,
                &lines,
            );
            let balance = BalanceKey {
                product_id: product.id(),
                owner_id,
                harvest_id: None,
            };
            expected.insert(settled(&repository, &entry).await.id(), balance);
        }
        let mut ids: Vec<Uuid> = expected.keys().copied().collect();
        ids.push(Uuid::now_v7());

        let found = find_moved_balances(&pool, product.company_id(), &ids).await;
        let elsewhere = find_moved_balances(&pool, Uuid::now_v7(), &ids).await;

        assert_eq!(found.unwrap(), expected);
        assert!(elsewhere.unwrap().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_has_a_balance_when_any_of_his_is_not_zero_in_that_company(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, other_company) = (Uuid::now_v7(), Uuid::now_v7());
        let [credit, debt, settled, elsewhere, unknown] = std::array::from_fn(|_| Uuid::now_v7());
        for (company, owner, quantity) in [
            (company_id, Some(credit), 1),
            (company_id, Some(debt), -1),
            (company_id, Some(settled), 0),
            (company_id, None, 500),
            (other_company, Some(elsewhere), 1),
        ] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, NULL, $4, 0)",
            )
            .bind(company)
            .bind(Uuid::now_v7())
            .bind(owner)
            .bind(quantity)
            .execute(&pool)
            .await
            .unwrap();
        }

        for (partner, expected) in [
            (credit, true),
            (debt, true),
            (settled, false),
            (elsewhere, false),
            (unknown, false),
        ] {
            assert_eq!(
                has_partner_balance(&pool, company_id, partner)
                    .await
                    .unwrap(),
                expected
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn find_harvests_on_lists_the_products_crop_harvests_containing_the_date_latest_first(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let product = soybean(company_id);
        register_products(&pool, &[&product]).await;
        let repository = PgHarvestRepository::new(pool.clone());
        let summer = harvest(
            company_id,
            "Soja 2025/26",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        let mut second = harvest(
            company_id,
            "Soja safrinha 2026",
            Crop::Soybean,
            "2026-01-15",
            "2026-07-31",
        );
        second.change_season(Some(HarvestSeason::Second));
        let mut removed = harvest(
            company_id,
            "Soja removida",
            Crop::Soybean,
            "2026-01-01",
            "2026-03-31",
        );
        removed.change_season(Some(HarvestSeason::Third));
        let before = harvest(
            company_id,
            "Soja 2024/25",
            Crop::Soybean,
            "2024-09-01",
            "2025-04-30",
        );
        let corn = harvest(
            company_id,
            "Milho 2026",
            Crop::Corn,
            "2026-01-01",
            "2026-07-31",
        );
        let foreign = harvest(
            Uuid::now_v7(),
            "Soja outra",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        for item in [&summer, &second, &removed, &before, &corn, &foreign] {
            repository.register(item, &action(item.id())).await.unwrap();
        }
        removed.remove();
        repository
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();

        let found = find_harvests_on(&pool, company_id, product.id(), date("2026-02-10"))
            .await
            .unwrap();
        let on_the_last_day = find_harvests_on(&pool, company_id, product.id(), date("2026-04-30"))
            .await
            .unwrap();
        let elsewhere = find_harvests_on(&pool, Uuid::now_v7(), product.id(), date("2026-02-10"))
            .await
            .unwrap();

        let ids: Vec<Uuid> = found.iter().map(|h| h.id).collect();
        assert_eq!(ids, [second.id(), summer.id()]);
        assert_eq!(found[0].season.as_deref(), Some("second"));
        assert_eq!(on_the_last_day.len(), 2);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn find_harvests_on_finds_nothing_for_a_product_outside_grain_or_a_date_without_harvest(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let grain = soybean(company_id);
        let fuel = diesel(company_id);
        register_products(&pool, &[&grain, &fuel]).await;
        let summer = harvest(
            company_id,
            "Soja 2025/26",
            Crop::Soybean,
            "2025-09-01",
            "2026-04-30",
        );
        PgHarvestRepository::new(pool.clone())
            .register(&summer, &action(summer.id()))
            .await
            .unwrap();

        let fuel_found = find_harvests_on(&pool, company_id, fuel.id(), date("2026-02-10"))
            .await
            .unwrap();
        let outside = find_harvests_on(&pool, company_id, grain.id(), date("2026-05-01"))
            .await
            .unwrap();
        let unknown = find_harvests_on(&pool, company_id, Uuid::now_v7(), date("2026-02-10"))
            .await
            .unwrap();

        assert!(fuel_found.is_empty());
        assert!(outside.is_empty());
        assert!(unknown.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn an_older_record_finds_its_removed_products_and_none_of_another_company(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let live = named(company_id, "Soja Convencional");
        let mut removed = named(company_id, "Soja Transgênica");
        let (purged, foreign) = (diesel(company_id), diesel(Uuid::now_v7()));
        register_products(&pool, &[&live, &removed, &purged, &foreign]).await;
        removed.remove();
        let repository = PgProductRepository::new(pool.clone());
        repository
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        repository
            .purge(&purged, &action(purged.id()), &[])
            .await
            .unwrap();
        let ids = [live.id(), removed.id(), purged.id(), foreign.id()];

        let mut found = find_recorded_products(&pool, company_id, &ids)
            .await
            .unwrap();
        let offered = find_products(&pool, company_id, &ids).await.unwrap();

        found.sort_by_key(|recorded| recorded.removed);
        let found: Vec<(&str, bool)> = found
            .iter()
            .map(|recorded| (recorded.product.name.as_str(), recorded.removed))
            .collect();
        assert_eq!(
            found,
            [("Soja Convencional", false), ("Soja Transgênica", true)]
        );
        assert_eq!(offered.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn search_product_ids_finds_a_name_part_removed_ones_included(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let live = named(company_id, "Soja Convencional");
        let mut gone = named(company_id, "Soja Transgênica");
        let other = diesel(company_id);
        register_products(&pool, &[&live, &gone, &other]).await;
        gone.remove();
        PgProductRepository::new(pool.clone())
            .save(&gone, &action(gone.id()))
            .await
            .unwrap();

        let found = search_product_ids(&pool, company_id, "SOJA", 200)
            .await
            .unwrap();

        assert_eq!(found, [live.id(), gone.id()]);
    }

    #[sqlx::test(migrations = false)]
    async fn search_product_ids_answers_nothing_for_a_document_phone_or_punctuation_only_term(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let product = named(company_id, "Soja 2025");
        register_products(&pool, &[&product]).await;

        for term in [
            "529.982.247-25",
            "52998224725",
            "(14) 96666-6666",
            "",
            "   ",
            " .-/ ",
            "%",
            "_",
            "\\",
        ] {
            let found = search_product_ids(&pool, company_id, term, 200)
                .await
                .unwrap();
            assert!(found.is_empty(), "{term:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn search_product_ids_never_treats_percent_or_underscore_as_wildcards(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let product = named(company_id, "Soja");
        register_products(&pool, &[&product]).await;

        for term in ["s_ja", "s%a", "so_a", "a%s"] {
            let found = search_product_ids(&pool, company_id, term, 200)
                .await
                .unwrap();
            assert!(found.is_empty(), "{term}");
        }
        assert_eq!(contains_pattern("a%b_c\\d"), "%a\\%b\\_c\\\\d%");
    }

    #[sqlx::test(migrations = false)]
    async fn search_product_ids_never_returns_another_companys_product(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let foreign = named(Uuid::now_v7(), "Soja");
        register_products(&pool, &[&foreign]).await;

        let found = search_product_ids(&pool, company_id, "soja", 200)
            .await
            .unwrap();

        assert!(found.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn search_product_ids_keeps_the_first_by_normalized_name_then_id_at_the_limit(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let last = named(company_id, "Soja Branca");
        let first = named(company_id, "Soja Amarela");
        let second = named(company_id, "SOJA AMARELA");
        register_products(&pool, &[&last, &second, &first]).await;
        let (low, high) = if first.id() < second.id() {
            (first.id(), second.id())
        } else {
            (second.id(), first.id())
        };

        let found = search_product_ids(&pool, company_id, "soja", 2)
            .await
            .unwrap();

        assert_eq!(found, [low, high]);
    }
}
