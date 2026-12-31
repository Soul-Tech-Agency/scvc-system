use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{corrupt, write_error};
use crate::application::repositories::traits::stock_balance_repository::{
    SeenBalance, StockBalanceFilter, StockBalanceRepository,
};
use crate::enterprise::entities::stock_balance::{StockBalance, StockBalanceRecord};
use crate::enterprise::value_objects::crop::Crop;

macro_rules! filter_balances {
    () => {
        " FROM inventory.stock_balances b
          JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
          WHERE b.company_id = $1
            AND ($2::uuid IS NULL OR b.product_id = $2)
            AND ($3::text = 'any' OR ($3 = 'none' AND b.owner_id IS NULL)
                 OR ($3 = 'one' AND b.owner_id = $4))
            AND ($5::text = 'any' OR ($5 = 'none' AND b.harvest_id IS NULL)
                 OR ($5 = 'one' AND b.harvest_id = $6))
            AND ($7::text IS NULL OR p.category = $7)
            AND ($8::text IS NULL OR p.subcategory = $8)
            AND ($9::boolean OR b.quantity <> 0)
            AND (NOT $10::boolean OR b.quantity < 0)
            AND (b.harvest_id IS NULL OR (b.owner_id IS NULL AND b.quantity < 0)
                 OR b.harvest_id <> ALL($11::uuid[]))
            AND ($12::uuid IS NULL OR NOT EXISTS (
                 SELECT 1 FROM inventory.negative_balance_dismissals d
                 WHERE d.company_id = b.company_id AND d.user_id = $12
                   AND d.product_id = b.product_id
                   AND d.owner_id IS NOT DISTINCT FROM b.owner_id
                   AND d.harvest_id IS NOT DISTINCT FROM b.harvest_id
                   AND d.covered_at IS NULL
                   AND b.quantity::numeric > 2 * d.quantity::numeric))"
    };
}

#[derive(sqlx::FromRow)]
struct BalanceRow {
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
}

pub struct PgStockBalanceRepository {
    pool: PgPool,
}

impl PgStockBalanceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StockBalanceRepository for PgStockBalanceRepository {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &StockBalanceFilter,
        page: &PageRequest,
    ) -> Result<Page<StockBalance>, RepositoryError> {
        let rows: Vec<BalanceRow> = sqlx::query_as(concat!(
            "SELECT b.company_id, b.product_id, b.owner_id, b.harvest_id, b.quantity, b.value",
            filter_balances!(),
            " ORDER BY p.name, b.product_id, b.owner_id NULLS FIRST, b.harvest_id NULLS FIRST
              LIMIT $13 OFFSET $14"
        ))
        .bind(company_id)
        .bind(filter.product_id)
        .bind(filter.owner.mode())
        .bind(filter.owner.id())
        .bind(filter.harvest.mode())
        .bind(filter.harvest.id())
        .bind(filter.category.as_deref())
        .bind(filter.subcategory.as_deref())
        .bind(filter.include_zero)
        .bind(filter.negative)
        .bind(&filter.without_harvests)
        .bind(filter.not_dismissed_by)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = rows
            .into_iter()
            .map(|row| {
                StockBalance::restore(StockBalanceRecord {
                    company_id: row.company_id,
                    product_id: row.product_id,
                    owner_id: row.owner_id,
                    harvest_id: row.harvest_id,
                    quantity: row.quantity,
                    value: row.value,
                })
                .map_err(corrupt)
            })
            .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filter_balances!()))
            .bind(company_id)
            .bind(filter.product_id)
            .bind(filter.owner.mode())
            .bind(filter.owner.id())
            .bind(filter.harvest.mode())
            .bind(filter.harvest.id())
            .bind(filter.category.as_deref())
            .bind(filter.subcategory.as_deref())
            .bind(filter.include_zero)
            .bind(filter.negative)
            .bind(&filter.without_harvests)
            .bind(filter.not_dismissed_by)
            .fetch_one(&self.pool)
            .await?;

        Ok(Page { items, total })
    }

    async fn quantities_by_harvest(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
    ) -> Result<HashMap<Option<Uuid>, i64>, RepositoryError> {
        let rows: Vec<(Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT harvest_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id IS NOT DISTINCT FROM $3",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn dismiss_negative(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        without_harvests: &[Uuid],
        seen: &[SeenBalance],
        action: ActionPerformed,
    ) -> Result<i64, RepositoryError> {
        let products: Vec<Uuid> = seen.iter().map(|seen| seen.product_id).collect();
        let owners: Vec<Option<Uuid>> = seen.iter().map(|seen| seen.owner_id).collect();
        let harvests: Vec<Option<Uuid>> = seen.iter().map(|seen| seen.harvest_id).collect();
        let quantities: Vec<i64> = seen.iter().map(|seen| seen.quantity).collect();
        let mut tx = self.pool.begin().await?;
        let hidden: Vec<(Uuid, Option<Uuid>, Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT b.product_id, b.owner_id, b.harvest_id, GREATEST(b.quantity, s.quantity)
             FROM inventory.stock_balances b
             JOIN UNNEST($4::uuid[], $5::uuid[], $6::uuid[], $7::bigint[])
               AS s(product_id, owner_id, harvest_id, quantity)
               ON s.product_id = b.product_id
              AND s.owner_id IS NOT DISTINCT FROM b.owner_id
              AND s.harvest_id IS NOT DISTINCT FROM b.harvest_id
             WHERE b.company_id = $1 AND b.quantity < 0
               AND (b.harvest_id IS NULL OR b.owner_id IS NULL OR b.harvest_id <> ALL($2::uuid[]))
               AND NOT EXISTS (
                 SELECT 1 FROM inventory.negative_balance_dismissals d
                 WHERE d.company_id = b.company_id AND d.user_id = $3
                   AND d.product_id = b.product_id
                   AND d.owner_id IS NOT DISTINCT FROM b.owner_id
                   AND d.harvest_id IS NOT DISTINCT FROM b.harvest_id
                   AND d.covered_at IS NULL
                   AND b.quantity::numeric > 2 * d.quantity::numeric)
             ORDER BY b.product_id, b.owner_id NULLS FIRST, b.harvest_id NULLS FIRST
             FOR SHARE OF b",
        )
        .bind(company_id)
        .bind(without_harvests)
        .bind(user_id)
        .bind(&products)
        .bind(&owners)
        .bind(&harvests)
        .bind(&quantities)
        .fetch_all(&mut *tx)
        .await
        .map_err(write_error)?;
        let found = hidden.len() as i64;
        if found == 0 {
            return Ok(0);
        }
        let ids: Vec<Uuid> = hidden.iter().map(|_| Uuid::now_v7()).collect();
        let products: Vec<Uuid> = hidden.iter().map(|row| row.0).collect();
        let owners: Vec<Option<Uuid>> = hidden.iter().map(|row| row.1).collect();
        let harvests: Vec<Option<Uuid>> = hidden.iter().map(|row| row.2).collect();
        let quantities: Vec<i64> = hidden.iter().map(|row| row.3).collect();
        sqlx::query(
            "INSERT INTO inventory.negative_balance_dismissals
               (id, company_id, user_id, product_id, owner_id, harvest_id, quantity, dismissed_at)
             SELECT k.id, $1, $2, k.product_id, k.owner_id, k.harvest_id, k.quantity, $3
             FROM UNNEST($4::uuid[], $5::uuid[], $6::uuid[], $7::uuid[], $8::bigint[])
               AS k(id, product_id, owner_id, harvest_id, quantity)
             ON CONFLICT (company_id, product_id, owner_id, harvest_id, user_id)
               WHERE covered_at IS NULL
             DO UPDATE SET quantity = EXCLUDED.quantity, dismissed_at = EXCLUDED.dismissed_at",
        )
        .bind(company_id)
        .bind(user_id)
        .bind(shared_kernel::now())
        .bind(&ids)
        .bind(&products)
        .bind(&owners)
        .bind(&harvests)
        .bind(&quantities)
        .execute(&mut *tx)
        .await
        .map_err(write_error)?;
        outbox::enqueue(
            &mut tx,
            &action.after(serde_json::json!({ "balances": found })),
            &[],
        )
        .await?;
        tx.commit().await?;
        Ok(found)
    }

    async fn partner_grain_by_harvest(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        crop: Crop,
        harvest_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT b.harvest_id, sum(b.quantity)::bigint
             FROM inventory.stock_balances b
             JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
             WHERE b.company_id = $1 AND b.owner_id = $2 AND b.harvest_id = ANY($3)
               AND p.category = 'grain' AND p.subcategory = $4
             GROUP BY b.harvest_id",
        )
        .bind(company_id)
        .bind(owner_id)
        .bind(harvest_ids)
        .bind(crop.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::queries::balance::{
        BalanceKey, GrainBalanceSummary, PartnerBalanceSummary,
    };
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::{
        MovementRecords, MovementRepository, NegativeBalance,
    };
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::repositories::traits::scope::{HarvestScope, OwnerScope};
    use crate::application::usecases::fixtures::{diesel, soybean, soybean_harvest};
    use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::queries::{
        find_balances, find_grain_balances, find_harvests, find_negative_grain_balances,
        find_negative_partner_balances, find_products,
    };
    use crate::infra::database::testing::{action, migrate};

    fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
        MovementRecords {
            actions: saved.iter().map(|movement| action(movement.id())).collect(),
            events: Vec::new(),
        }
    }

    async fn enter(
        pool: &PgPool,
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
        cost: i64,
    ) {
        enter_from(
            pool,
            MovementOrigin::Manual,
            product,
            owner_id,
            harvest_id,
            quantity,
            cost,
        )
        .await;
    }

    async fn enter_from(
        pool: &PgPool,
        origin: MovementOrigin,
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
        cost: i64,
    ) {
        let movement = Movement::new(MovementDraft {
            company_id: product.company_id(),
            kind: MovementKind::Entry,
            origin,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                product.company_id(),
                product.id(),
                owner_id,
                harvest_id,
                quantity,
                LineCost::Known(cost),
            )],
        })
        .unwrap();
        PgMovementRepository::with_open_months(pool.clone())
            .register(&[movement], None, &records)
            .await
            .unwrap();
    }

    async fn zero(pool: &PgPool, product: &Product) {
        sqlx::query(
            "UPDATE inventory.stock_balances SET quantity = 0, value = 0
             WHERE product_id = $1 AND owner_id IS NULL",
        )
        .bind(product.id())
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_balances_with_their_filters_hiding_only_the_zero_ones(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let mut removed = crate::application::usecases::fixtures::urea(company_id);
        for product in [&soybean, &diesel, &removed] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let joao = Uuid::now_v7();
        enter(
            &pool,
            &soybean,
            Some(joao),
            Some(harvest.id()),
            12_500_000,
            0,
        )
        .await;
        enter(&pool, &soybean, None, None, 3_000_000, 0).await;
        enter(&pool, &diesel, None, None, 3_000_000, 1_830_000).await;
        enter(&pool, &removed, None, None, 10, 1).await;
        zero(&pool, &removed).await;
        removed.remove();
        products
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        let repository = PgStockBalanceRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();
        let list = |filter: StockBalanceFilter| {
            let repository = &repository;
            async move { repository.list(company_id, &filter, &page).await.unwrap() }
        };

        let default = list(StockBalanceFilter::default()).await;
        let own = list(StockBalanceFilter {
            owner: OwnerScope::Company,
            ..StockBalanceFilter::default()
        })
        .await;
        let without = list(StockBalanceFilter {
            harvest: HarvestScope::Without,
            ..StockBalanceFilter::default()
        })
        .await;
        let in_harvest = list(StockBalanceFilter {
            harvest: HarvestScope::Harvest(harvest.id()),
            ..StockBalanceFilter::default()
        })
        .await;
        let fuel = list(StockBalanceFilter {
            category: Some("fuel".to_string()),
            ..StockBalanceFilter::default()
        })
        .await;
        let zeros = list(StockBalanceFilter {
            include_zero: true,
            ..StockBalanceFilter::default()
        })
        .await;

        assert_eq!(default.total, 3);
        assert_eq!(default.items[0].product_id(), diesel.id());
        assert_eq!(own.total, 2);
        assert_eq!(without.total, 2);
        assert_eq!(in_harvest.items[0].owner_id(), Some(joao));
        assert_eq!(fuel.items[0].value(), 1_830_000);
        assert_eq!(zeros.total, 4);

        let quantities = repository
            .quantities_by_harvest(company_id, soybean.id(), Some(joao))
            .await
            .unwrap();
        assert_eq!(quantities.get(&Some(harvest.id())), Some(&12_500_000));
    }

    #[sqlx::test(migrations = false)]
    async fn a_negative_balance_shows_by_default_and_alone_with_the_negative_filter(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let elsewhere = crate::application::usecases::fixtures::soybean(Uuid::now_v7());
        let products = PgProductRepository::new(pool.clone());
        for product in [&soybean, &elsewhere] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let joao = Uuid::now_v7();
        enter(&pool, &soybean, None, None, 1_000, 0).await;
        for product in [&soybean, &elsewhere] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, NULL, -700, 0)",
            )
            .bind(product.company_id())
            .bind(product.id())
            .bind(joao)
            .execute(&pool)
            .await
            .unwrap();
        }
        let repository = PgStockBalanceRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();

        let default = repository
            .list(company_id, &StockBalanceFilter::default(), &page)
            .await
            .unwrap();
        let negative = repository
            .list(
                company_id,
                &StockBalanceFilter {
                    negative: true,
                    ..StockBalanceFilter::default()
                },
                &page,
            )
            .await
            .unwrap();

        assert_eq!(default.total, 2);
        assert_eq!(negative.total, 1);
        assert_eq!(negative.items[0].quantity(), -700);
        assert_eq!(negative.items[0].company_id(), company_id);
        assert_eq!(negative.items[0].owner_id(), Some(joao));
    }

    #[sqlx::test(migrations = false)]
    async fn a_dismissed_balance_is_hidden_from_one_person_until_it_is_negative_again(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        PgProductRepository::new(pool.clone())
            .register(&soybean, &action(soybean.id()))
            .await
            .unwrap();
        let (joao, maria) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let owe = |owner_id: Uuid, quantity: i64| {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, NULL, $4, 0)
                 ON CONFLICT (company_id, product_id, owner_id, harvest_id)
                 DO UPDATE SET quantity = $4, value = 0",
            )
            .bind(company_id)
            .bind(soybean.id())
            .bind(owner_id)
            .bind(quantity)
            .execute(&pool)
        };
        let repository = PgStockBalanceRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();
        let shown = |user_id: Option<Uuid>| {
            let repository = &repository;
            async move {
                let filter = StockBalanceFilter {
                    negative: true,
                    not_dismissed_by: user_id,
                    ..StockBalanceFilter::default()
                };
                let found = repository.list(company_id, &filter, &page).await.unwrap();
                assert_eq!(found.items.len() as i64, found.total);
                found.total
            }
        };
        let dismiss = |owner_id: Uuid, quantity: i64| {
            let repository = &repository;
            let seen = [SeenBalance {
                product_id: soybean.id(),
                owner_id: Some(owner_id),
                harvest_id: None,
                quantity,
            }];
            async move {
                repository
                    .dismiss_negative(company_id, ana, &[], &seen, action(company_id))
                    .await
                    .unwrap()
            }
        };
        owe(joao, -700).await.unwrap();

        assert_eq!(dismiss(maria, -5).await, 0);
        assert_eq!(shown(Some(ana)).await, 1);
        assert_eq!(dismiss(joao, -700).await, 1);
        assert_eq!(dismiss(joao, -700).await, 0);
        assert_eq!(shown(Some(ana)).await, 0);
        assert_eq!(shown(Some(bruno)).await, 1);
        assert_eq!(shown(None).await, 1);

        owe(joao, -1_399).await.unwrap();
        assert_eq!(shown(Some(ana)).await, 0);
        owe(joao, -1_400).await.unwrap();
        assert_eq!(shown(Some(ana)).await, 1);
        assert_eq!(dismiss(joao, -1_400).await, 1);
        assert_eq!(shown(Some(ana)).await, 0);

        owe(maria, -300_000).await.unwrap();
        assert_eq!(dismiss(maria, -10).await, 1);
        assert_eq!(shown(Some(ana)).await, 1);
        assert_eq!(dismiss(maria, i64::MIN).await, 1);
        assert_eq!(shown(Some(ana)).await, 0);
        owe(maria, -600_000).await.unwrap();
        assert_eq!(shown(Some(ana)).await, 1);
        owe(maria, -300_000).await.unwrap();

        enter(&pool, &soybean, Some(joao), None, 1_400, 0).await;
        owe(joao, -1).await.unwrap();
        assert_eq!(shown(Some(ana)).await, 1);
        assert_eq!(dismiss(joao, -1).await, 1);

        let kept: (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(covered_at) FROM inventory.negative_balance_dismissals
             WHERE user_id = $1",
        )
        .bind(ana)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(kept, (3, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn the_public_queries_answer_for_the_company_only(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let mut removed = diesel(company_id);
        let products = PgProductRepository::new(pool.clone());
        for product in [&soybean, &removed] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        removed.remove();
        products
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        enter(&pool, &soybean, None, Some(harvest.id()), 500, 0).await;

        let found = find_products(&pool, company_id, &[soybean.id(), removed.id()])
            .await
            .unwrap();
        let elsewhere = find_products(&pool, Uuid::now_v7(), &[soybean.id()])
            .await
            .unwrap();
        let harvests = find_harvests(&pool, company_id, &[harvest.id()])
            .await
            .unwrap();
        let kept = BalanceKey {
            product_id: soybean.id(),
            owner_id: None,
            harvest_id: Some(harvest.id()),
        };
        let missing = BalanceKey {
            product_id: soybean.id(),
            owner_id: None,
            harvest_id: None,
        };
        let balances = find_balances(&pool, company_id, &[kept, missing])
            .await
            .unwrap();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].category, "grain");
        assert_eq!(found[0].subcategory.as_deref(), Some("soybean"));
        assert_eq!(found[0].unit, "kilogram");
        assert!(elsewhere.is_empty());
        assert_eq!(harvests[0].crop, "soybean");
        assert_eq!(balances[&kept], 500);
        assert_eq!(balances[&missing], 0);
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_grain_balances_not_zero_of_the_company_per_harvest(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let other = crate::application::usecases::fixtures::soybean(Uuid::now_v7());
        for product in [&soybean, &diesel, &other] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvests = PgHarvestRepository::new(pool.clone());
        let current = soybean_harvest(company_id);
        let previous = crate::application::usecases::fixtures::harvest(
            company_id,
            "Soja 2024/25",
            crate::enterprise::value_objects::crop::Crop::Soybean,
            "2024-09-01",
            "2025-04-30",
        );
        let elsewhere = soybean_harvest(other.company_id());
        for harvest in [&current, &previous, &elsewhere] {
            harvests
                .register(harvest, &action(harvest.id()))
                .await
                .unwrap();
        }
        let (magno, joao) = (Uuid::now_v7(), Uuid::now_v7());
        enter(&pool, &soybean, None, Some(current.id()), 60_000, 0).await;
        enter(&pool, &soybean, Some(magno), Some(current.id()), 120_000, 0).await;
        enter(&pool, &soybean, Some(joao), Some(previous.id()), 30_000, 0).await;
        enter(&pool, &soybean, Some(joao), None, 6_000, 0).await;
        enter(&pool, &diesel, None, None, 1_000, 600).await;
        enter(&pool, &other, None, Some(elsewhere.id()), 9_000, 0).await;
        sqlx::query(
            "UPDATE inventory.stock_balances SET quantity = 0, value = 0
             WHERE product_id = $1 AND owner_id IS NULL",
        )
        .bind(soybean.id())
        .execute(&pool)
        .await
        .unwrap();

        let ana = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, $4, -5000, 0)",
        )
        .bind(company_id)
        .bind(soybean.id())
        .bind(ana)
        .bind(current.id())
        .execute(&pool)
        .await
        .unwrap();
        let in_current = find_grain_balances(&pool, company_id, Some(current.id()))
            .await
            .unwrap();
        let all = find_grain_balances(&pool, company_id, None).await.unwrap();

        assert_eq!(
            in_current,
            vec![
                GrainBalanceSummary {
                    product_id: soybean.id(),
                    owner_id: Some(magno),
                    harvest_id: Some(current.id()),
                    quantity: 120_000,
                },
                GrainBalanceSummary {
                    product_id: soybean.id(),
                    owner_id: Some(ana),
                    harvest_id: Some(current.id()),
                    quantity: -5_000,
                },
            ]
        );
        let mut found: Vec<(Option<Uuid>, Option<Uuid>, i64)> = all
            .iter()
            .map(|balance| (balance.owner_id, balance.harvest_id, balance.quantity))
            .collect();
        found.sort();
        let mut expected = vec![
            (Some(magno), Some(current.id()), 120_000),
            (Some(joao), Some(previous.id()), 30_000),
            (Some(joao), None, 6_000),
            (Some(ana), Some(current.id()), -5_000),
        ];
        expected.sort();
        assert_eq!(found, expected);
        assert!(all.iter().all(|balance| balance.product_id == soybean.id()));
    }

    async fn insert_balance(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Uuid,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn negative_grain_balances_are_only_the_asked_owners_grain_debts_in_the_company(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let other = crate::application::usecases::fixtures::soybean(Uuid::now_v7());
        for product in [&soybean, &diesel, &other] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let (magno, clovis, joao) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let current = Some(harvest.id());
        insert_balance(&pool, company_id, soybean.id(), magno, current, -180_000).await;
        insert_balance(&pool, company_id, soybean.id(), magno, None, -6_000).await;
        insert_balance(&pool, company_id, soybean.id(), clovis, current, 60_000).await;
        insert_balance(&pool, company_id, diesel.id(), magno, None, -1_000).await;
        insert_balance(&pool, company_id, soybean.id(), joao, current, -9_000).await;
        insert_balance(&pool, other.company_id(), other.id(), magno, None, -3_000).await;

        let found = find_negative_grain_balances(&pool, company_id, &[magno, clovis])
            .await
            .unwrap();
        let none = find_negative_grain_balances(&pool, company_id, &[])
            .await
            .unwrap();

        assert_eq!(
            found,
            vec![
                GrainBalanceSummary {
                    product_id: soybean.id(),
                    owner_id: Some(magno),
                    harvest_id: current,
                    quantity: -180_000,
                },
                GrainBalanceSummary {
                    product_id: soybean.id(),
                    owner_id: Some(magno),
                    harvest_id: None,
                    quantity: -6_000,
                },
            ]
        );
        assert!(none.is_empty());
    }

    struct PartnerDebts {
        company_id: Uuid,
        soybean: Product,
        cracked_corn: Product,
        diesel: Product,
        current: Option<Uuid>,
        magno: Uuid,
        clovis: Uuid,
        joao: Uuid,
    }

    async fn partner_debts(pool: &PgPool) -> PartnerDebts {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let soybean = soybean(company_id);
        let diesel = diesel(company_id);
        let cracked_corn = Product::new(
            company_id,
            "Quirera de milho",
            ProductCategory::AnimalFeed(FeedType::CrackedCorn),
            MeasurementUnit::Kilogram,
        )
        .unwrap();
        let other = crate::application::usecases::fixtures::soybean(Uuid::now_v7());
        for product in [&soybean, &diesel, &cracked_corn, &other] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let (magno, clovis, joao) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let current = Some(harvest.id());
        insert_balance(pool, company_id, soybean.id(), magno, None, -6_000).await;
        insert_balance(pool, company_id, soybean.id(), magno, current, -180_000).await;
        insert_balance(pool, company_id, soybean.id(), clovis, current, 60_000).await;
        insert_balance(pool, company_id, soybean.id(), joao, current, -9_000).await;
        insert_balance(pool, company_id, cracked_corn.id(), magno, None, -15_000).await;
        insert_balance(pool, company_id, diesel.id(), joao, None, -1_000).await;
        insert_balance(pool, other.company_id(), other.id(), magno, None, -3_000).await;
        PartnerDebts {
            company_id,
            soybean,
            cracked_corn,
            diesel,
            current,
            magno,
            clovis,
            joao,
        }
    }

    fn debt(
        product: &Product,
        category: &str,
        owner_id: Uuid,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) -> PartnerBalanceSummary {
        PartnerBalanceSummary {
            product_id: product.id(),
            category: category.to_string(),
            owner_id,
            harvest_id,
            quantity,
        }
    }

    fn in_product_order(mut groups: Vec<Vec<PartnerBalanceSummary>>) -> Vec<PartnerBalanceSummary> {
        groups.sort_by_key(|group| group[0].product_id);
        groups.into_iter().flatten().collect()
    }

    #[sqlx::test(migrations = false)]
    async fn negative_partner_balances_of_every_partner_are_every_category_in_the_company_in_order(
        pool: PgPool,
    ) {
        let debts = partner_debts(&pool).await;
        let mut soybean_current = vec![
            debt(
                &debts.soybean,
                "grain",
                debts.magno,
                debts.current,
                -180_000,
            ),
            debt(&debts.soybean, "grain", debts.joao, debts.current, -9_000),
        ];
        soybean_current.sort_by_key(|balance| balance.owner_id);
        soybean_current.push(debt(&debts.soybean, "grain", debts.magno, None, -6_000));

        let found = find_negative_partner_balances(&pool, debts.company_id, None)
            .await
            .unwrap();

        assert_eq!(
            found,
            in_product_order(vec![
                soybean_current,
                vec![debt(
                    &debts.cracked_corn,
                    "animal_feed",
                    debts.magno,
                    None,
                    -15_000
                )],
                vec![debt(&debts.diesel, "fuel", debts.joao, None, -1_000)],
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn negative_partner_balances_of_asked_owners_include_their_residue_debts(pool: PgPool) {
        let debts = partner_debts(&pool).await;

        let found = find_negative_partner_balances(
            &pool,
            debts.company_id,
            Some(&[debts.magno, debts.clovis]),
        )
        .await
        .unwrap();
        let none = find_negative_partner_balances(&pool, debts.company_id, Some(&[]))
            .await
            .unwrap();

        assert_eq!(
            found,
            in_product_order(vec![
                vec![
                    debt(
                        &debts.soybean,
                        "grain",
                        debts.magno,
                        debts.current,
                        -180_000
                    ),
                    debt(&debts.soybean, "grain", debts.magno, None, -6_000),
                ],
                vec![debt(
                    &debts.cracked_corn,
                    "animal_feed",
                    debts.magno,
                    None,
                    -15_000
                )],
            ])
        );
        assert!(none.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn negative_grain_balances_leave_out_the_residue_and_other_categories(pool: PgPool) {
        let debts = partner_debts(&pool).await;

        let found =
            find_negative_grain_balances(&pool, debts.company_id, &[debts.magno, debts.joao])
                .await
                .unwrap();

        assert!(
            found
                .iter()
                .all(|balance| balance.product_id == debts.soybean.id())
        );
        assert_eq!(found.len(), 3);
    }

    #[sqlx::test(migrations = false)]
    async fn negative_grain_balances_equal_the_grain_rows_of_the_partner_balances(pool: PgPool) {
        let debts = partner_debts(&pool).await;
        let owners = [debts.magno, debts.clovis, debts.joao];

        let grain = find_negative_grain_balances(&pool, debts.company_id, &owners)
            .await
            .unwrap();
        let expected: Vec<GrainBalanceSummary> =
            find_negative_partner_balances(&pool, debts.company_id, Some(&owners))
                .await
                .unwrap()
                .into_iter()
                .filter(|balance| balance.category == "grain")
                .map(|balance| GrainBalanceSummary {
                    product_id: balance.product_id,
                    owner_id: Some(balance.owner_id),
                    harvest_id: balance.harvest_id,
                    quantity: balance.quantity,
                })
                .collect();

        assert_eq!(
            grain,
            vec![
                GrainBalanceSummary {
                    product_id: debts.soybean.id(),
                    owner_id: Some(debts.magno.min(debts.joao)),
                    harvest_id: debts.current,
                    quantity: if debts.magno < debts.joao {
                        -180_000
                    } else {
                        -9_000
                    },
                },
                GrainBalanceSummary {
                    product_id: debts.soybean.id(),
                    owner_id: Some(debts.magno.max(debts.joao)),
                    harvest_id: debts.current,
                    quantity: if debts.magno < debts.joao {
                        -9_000
                    } else {
                        -180_000
                    },
                },
                GrainBalanceSummary {
                    product_id: debts.soybean.id(),
                    owner_id: Some(debts.magno),
                    harvest_id: None,
                    quantity: -6_000,
                },
            ]
        );
        assert_eq!(grain, expected);
        assert!(
            find_negative_grain_balances(&pool, debts.company_id, &[])
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn negative_partner_balances_of_a_removed_product_still_show(pool: PgPool) {
        let debts = partner_debts(&pool).await;
        sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
            .bind(debts.cracked_corn.id())
            .execute(&pool)
            .await
            .unwrap();

        let found = find_negative_partner_balances(&pool, debts.company_id, Some(&[debts.magno]))
            .await
            .unwrap();

        assert!(found.contains(&debt(
            &debts.cracked_corn,
            "animal_feed",
            debts.magno,
            None,
            -15_000
        )));
    }

    #[sqlx::test(migrations = false)]
    async fn negative_partner_balances_of_another_company_are_not_found(pool: PgPool) {
        let debts = partner_debts(&pool).await;

        let found = find_negative_partner_balances(&pool, Uuid::now_v7(), None)
            .await
            .unwrap();
        let asked = find_negative_partner_balances(&pool, Uuid::now_v7(), Some(&[debts.magno]))
            .await
            .unwrap();

        assert!(found.is_empty());
        assert!(asked.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_negative_balances_check_counts_per_category_and_writes_nothing(pool: PgPool) {
        let debts = partner_debts(&pool).await;
        let file = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../docs/ops/checks/negative-partner-balances-by-category.sql"
        ));
        assert!(file.contains("BEGIN READ ONLY;"));
        assert!(file.trim_end().ends_with("ROLLBACK;"));
        assert!(file.contains(":'company_id'::uuid"));
        let statement: String = file
            .lines()
            .filter(|line| !line.starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n")
            .replace("BEGIN READ ONLY;", "")
            .replace("ROLLBACK;", "")
            .replace(":'company_id'", "$1");
        let upper = statement.to_uppercase();
        for word in [
            "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "TRUNCATE", "NAME",
        ] {
            assert!(!upper.contains(word), "{word}");
        }

        let mut transaction = pool.begin().await.unwrap();
        sqlx::query("SET TRANSACTION READ ONLY")
            .execute(&mut *transaction)
            .await
            .unwrap();
        let rows: Vec<(String, Option<String>, String, i64, i64, i64)> = sqlx::query_as(
            sqlx::AssertSqlSafe(format!(
            "SELECT category, subcategory, unit, negative_balances, partners, total_quantity::bigint FROM ({}) AS check_rows",
            statement.trim().trim_end_matches(';')
        )),
        )
        .bind(debts.company_id)
        .fetch_all(&mut *transaction)
        .await
        .unwrap();
        transaction.rollback().await.unwrap();

        let by_category: Vec<(&str, i64, i64, i64)> = rows
            .iter()
            .map(|row| (row.0.as_str(), row.3, row.4, row.5))
            .collect();
        assert_eq!(
            by_category,
            vec![
                ("animal_feed", 1, 1, -15_000),
                ("fuel", 1, 1, -1_000),
                ("grain", 3, 2, -195_000),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_of_a_product_removed_meanwhile_still_shows_in_the_list(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let mut diesel = diesel(company_id);
        products
            .register(&diesel, &action(diesel.id()))
            .await
            .unwrap();
        diesel.remove();
        products.save(&diesel, &action(diesel.id())).await.unwrap();
        enter_from(
            &pool,
            MovementOrigin::InputPurchase(Uuid::now_v7()),
            &diesel,
            None,
            None,
            1_000,
            600,
        )
        .await;

        let listed = PgStockBalanceRepository::new(pool.clone())
            .list(
                company_id,
                &StockBalanceFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(listed.total, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_a_reversal_puts_back_into_a_removed_harvest_still_shows_in_the_list(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let soybean = soybean(company_id);
        let mut harvest = soybean_harvest(company_id);
        PgProductRepository::new(pool.clone())
            .register(&soybean, &action(soybean.id()))
            .await
            .unwrap();
        let harvests = PgHarvestRepository::new(pool.clone());
        harvests
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let joao = Uuid::now_v7();
        let movements = PgMovementRepository::with_open_months(pool.clone());
        let line = |quantity| {
            MovementLine::new(
                company_id,
                soybean.id(),
                Some(joao),
                Some(harvest.id()),
                quantity,
                LineCost::Known(0),
            )
        };
        let draft = |kind, lines| MovementDraft {
            company_id,
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        };
        let entry = Movement::new(draft(MovementKind::Entry, vec![line(100)])).unwrap();
        let exit = Movement::new(draft(MovementKind::Exit, vec![line(-100)])).unwrap();
        for movement in [entry, exit] {
            movements
                .register(&[movement], None, &records)
                .await
                .unwrap();
        }
        harvest.remove();
        harvests
            .save(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let repository = PgStockBalanceRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();
        let hidden = repository
            .list(company_id, &StockBalanceFilter::default(), &page)
            .await
            .unwrap();

        let exits = movements
            .list(
                company_id,
                &crate::application::repositories::traits::movement_repository::MovementFilter {
                    kind: Some(MovementKind::Exit),
                    ..Default::default()
                },
                &page,
            )
            .await
            .unwrap();
        let reversal = Movement::reversal(&exits.items[0], Utc::now()).unwrap();
        movements
            .register(&[reversal], None, &records)
            .await
            .unwrap();
        let shown = repository
            .list(company_id, &StockBalanceFilter::default(), &page)
            .await
            .unwrap();
        let in_harvest = repository
            .list(
                company_id,
                &StockBalanceFilter {
                    harvest: HarvestScope::Harvest(harvest.id()),
                    ..StockBalanceFilter::default()
                },
                &page,
            )
            .await
            .unwrap();

        assert_eq!(hidden.total, 0);
        assert_eq!(shown.total, 1);
        assert_eq!(shown.items[0].harvest_id(), Some(harvest.id()));
        assert_eq!(shown.items[0].quantity(), 100);
        assert_eq!(in_harvest.total, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_total_and_the_pages_count_the_removed_products_too(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let products = PgProductRepository::new(pool.clone());
        let mut stocked = Vec::new();
        let template = diesel(company_id);
        for (index, name) in ["Diesel A", "Diesel B", "Diesel C"].into_iter().enumerate() {
            let product =
                Product::new(company_id, name, *template.category(), template.unit()).unwrap();
            products
                .register(&product, &action(product.id()))
                .await
                .unwrap();
            let removed_later = index == 1;
            let origin = if removed_later {
                MovementOrigin::InputPurchase(Uuid::now_v7())
            } else {
                MovementOrigin::Manual
            };
            enter_from(&pool, origin, &product, None, None, 10, 5).await;
            if removed_later {
                sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
                    .bind(product.id())
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            stocked.push(product);
        }
        let repository = PgStockBalanceRepository::new(pool.clone());

        let first = repository
            .list(
                company_id,
                &StockBalanceFilter::default(),
                &PageRequest::new(Some(1), Some(2)).unwrap(),
            )
            .await
            .unwrap();
        let second = repository
            .list(
                company_id,
                &StockBalanceFilter::default(),
                &PageRequest::new(Some(2), Some(2)).unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(first.total, 3);
        assert_eq!(second.total, 3);
        let ids: Vec<Uuid> = first
            .items
            .iter()
            .chain(&second.items)
            .map(|balance| balance.product_id())
            .collect();
        assert_eq!(
            ids,
            stocked.iter().map(Product::id).collect::<Vec<_>>(),
            "ordered by product name, the removed one in its place"
        );
    }
    #[sqlx::test(migrations = false)]
    async fn a_partners_grain_is_summed_per_harvest_and_nothing_else_of_the_company_counts(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let grain = |name: &str, crop| {
            Product::new(
                company_id,
                name,
                ProductCategory::Grain(crop),
                MeasurementUnit::Kilogram,
            )
            .unwrap()
        };
        let soybean = soybean(company_id);
        let damaged = grain("Soja avariada", Crop::Soybean);
        let corn = grain("Milho", Crop::Corn);
        let elsewhere = crate::application::usecases::fixtures::soybean(other_company);
        for product in [&soybean, &damaged, &corn, &elsewhere] {
            PgProductRepository::new(pool.clone())
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let (farm, joao) = (Uuid::now_v7(), Uuid::now_v7());
        let (current, previous, not_asked) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        for (product, owner_id, harvest_id, quantity) in [
            (&soybean, Some(farm), Some(current), 700),
            (&damaged, Some(farm), Some(current), -100),
            (&soybean, Some(farm), Some(previous), -40),
            (&corn, Some(farm), Some(current), 5_000),
            (&soybean, Some(farm), Some(not_asked), 5_000),
            (&soybean, Some(farm), None, 5_000),
            (&soybean, Some(joao), Some(current), 5_000),
            (&soybean, None, Some(current), 5_000),
            (&elsewhere, Some(farm), Some(current), 5_000),
        ] {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, $4, $5, 0)",
            )
            .bind(product.company_id())
            .bind(product.id())
            .bind(owner_id)
            .bind(harvest_id)
            .bind(quantity)
            .execute(&pool)
            .await
            .unwrap();
        }

        let quantities = PgStockBalanceRepository::new(pool)
            .partner_grain_by_harvest(
                company_id,
                farm,
                Crop::Soybean,
                &[current, previous, Uuid::now_v7()],
            )
            .await
            .unwrap();

        assert_eq!(quantities, HashMap::from([(current, 600), (previous, -40)]));
    }
}
