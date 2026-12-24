use std::collections::HashMap;

use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::queries::harvest::HarvestSummary;
use crate::application::queries::product::ProductSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StockOwner {
    Company,
    ThirdParties,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurrentHarvestSeason<'a> {
    Any,
    Untyped,
    Typed(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThirdPartyGrainSummary {
    pub product_id: Uuid,
    pub owner_id: Uuid,
    pub quantity: i64,
}

type HarvestRow = (Uuid, String, String, Option<String>, NaiveDate, NaiveDate);

type ProductRow = (Uuid, String, String, Option<String>, String);

macro_rules! company_products {
    ($category:literal) => {
        concat!(
            "SELECT id, name, category, subcategory, unit FROM inventory.products
             WHERE company_id = $1 AND deleted_at IS NULL",
            $category,
            " ORDER BY name, id"
        )
    };
}

macro_rules! current_harvests {
    ($season:literal) => {
        concat!(
            "SELECT id, name, crop, season, starts_on, ends_on FROM inventory.harvests
             WHERE company_id = $1 AND crop = $2 AND deleted_at IS NULL
               AND daterange(starts_on, ends_on, '[]') @> $3",
            $season,
            " ORDER BY starts_on, name, id"
        )
    };
}

pub async fn sum_stock_by_product(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_ids: &[Uuid],
    harvest_id: Option<Uuid>,
    owner: StockOwner,
    left_out: &[Uuid],
) -> Result<HashMap<Uuid, i64>, RepositoryError> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT p.id, COALESCE(sum(b.quantity), 0)::bigint
         FROM inventory.products p
         LEFT JOIN inventory.stock_balances b
           ON b.company_id = p.company_id AND b.product_id = p.id
          AND b.harvest_id IS NOT DISTINCT FROM $3
          AND (b.owner_id IS NULL) = $4
          AND ($4 OR (b.quantity > 0 AND b.owner_id <> ALL($5)))
         WHERE p.company_id = $1 AND p.id = ANY($2)
         GROUP BY p.id",
    )
    .bind(company_id)
    .bind(product_ids)
    .bind(harvest_id)
    .bind(owner == StockOwner::Company)
    .bind(left_out)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

pub async fn find_third_party_grain(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ThirdPartyGrainSummary>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT b.product_id, b.owner_id, sum(b.quantity)::bigint
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1 AND p.category = 'grain'
           AND b.owner_id IS NOT NULL AND b.quantity > 0
         GROUP BY b.product_id, b.owner_id
         ORDER BY b.product_id, b.owner_id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(product_id, owner_id, quantity)| ThirdPartyGrainSummary {
            product_id,
            owner_id,
            quantity,
        })
        .collect())
}

pub async fn find_grain_products(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ProductSummary>, RepositoryError> {
    let rows: Vec<ProductRow> = sqlx::query_as(company_products!(" AND category = 'grain'"))
        .bind(company_id)
        .fetch_all(conn)
        .await?;
    Ok(rows.into_iter().map(product_summary).collect())
}

pub async fn find_company_products(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ProductSummary>, RepositoryError> {
    let rows: Vec<ProductRow> = sqlx::query_as(company_products!(""))
        .bind(company_id)
        .fetch_all(conn)
        .await?;
    Ok(rows.into_iter().map(product_summary).collect())
}

pub async fn count_negative_partner_balances(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*)
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1 AND b.quantity < 0 AND b.owner_id IS NOT NULL",
    )
    .bind(company_id)
    .fetch_one(conn)
    .await?)
}

pub async fn find_harvests_by_crop(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    let rows: Vec<HarvestRow> = sqlx::query_as(
        "SELECT id, name, crop, season, starts_on, ends_on FROM inventory.harvests
         WHERE company_id = $1 AND deleted_at IS NULL
         ORDER BY crop, starts_on DESC, id DESC",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(harvest_summary).collect())
}

pub async fn find_current_harvests(
    conn: &mut PgConnection,
    company_id: Uuid,
    crop: &str,
    today: NaiveDate,
    season: CurrentHarvestSeason<'_>,
) -> Result<Vec<HarvestSummary>, RepositoryError> {
    let query = match season {
        CurrentHarvestSeason::Any => sqlx::query_as(current_harvests!("")),
        CurrentHarvestSeason::Untyped | CurrentHarvestSeason::Typed(_) => sqlx::query_as(
            current_harvests!(" AND COALESCE(season, '') = COALESCE($4, '')"),
        ),
    }
    .bind(company_id)
    .bind(crop)
    .bind(today);
    let query = match season {
        CurrentHarvestSeason::Any => query,
        CurrentHarvestSeason::Untyped => query.bind(None::<&str>),
        CurrentHarvestSeason::Typed(season) => query.bind(Some(season)),
    };
    let rows: Vec<HarvestRow> = query.fetch_all(conn).await?;
    Ok(rows.into_iter().map(harvest_summary).collect())
}

fn product_summary((id, name, category, subcategory, unit): ProductRow) -> ProductSummary {
    ProductSummary {
        id,
        name,
        category,
        subcategory,
        unit,
    }
}

fn harvest_summary((id, name, crop, season, starts_on, ends_on): HarvestRow) -> HarvestSummary {
    HarvestSummary {
        id,
        name,
        crop,
        season,
        starts_on,
        ends_on,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use shared_kernel::Actor;
    use sqlx::{Connection, PgPool};

    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{date, diesel, harvest, member, soybean};
    use crate::application::usecases::harvest::list::{ListHarvestsRequest, ListHarvestsUseCase};
    use crate::application::usecases::stock_balance::list::{
        ListStockBalancesRequest, ListStockBalancesUseCase,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::harvest_season::HarvestSeason;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::queries::{
        find_grain_balances, find_harvests, find_harvests_on, find_negative_partner_balances,
        find_products,
    };
    use crate::infra::database::stock_balance_repository::PgStockBalanceRepository;
    use crate::infra::database::testing::{action, migrate};

    async fn insert_balance(
        pool: &PgPool,
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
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
        .execute(pool)
        .await
        .unwrap();
    }

    struct Seed {
        company_id: Uuid,
        soybean: Product,
        corn: Product,
        quirera: Product,
        diesel: Product,
        removed: Product,
        idle: Product,
        foreign: Product,
        current: Harvest,
        previous: Harvest,
        foreign_harvest: Harvest,
    }

    async fn seed(pool: &PgPool) -> Seed {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let other_company_id = Uuid::now_v7();
        let product = |name: &str, category: ProductCategory| {
            Product::new(company_id, name, category, MeasurementUnit::Kilogram).unwrap()
        };
        let mut seed = Seed {
            company_id,
            soybean: soybean(company_id),
            corn: product("Milho", ProductCategory::Grain(Crop::Corn)),
            quirera: product(
                "Quirera de milho",
                ProductCategory::AnimalFeed(FeedType::CrackedCorn),
            ),
            diesel: diesel(company_id),
            removed: product("Soja antiga", ProductCategory::Grain(Crop::Soybean)),
            idle: product("Trigo", ProductCategory::Grain(Crop::Wheat)),
            foreign: soybean(other_company_id),
            current: harvest(
                company_id,
                "Soja 2026/27",
                Crop::Soybean,
                "2026-09-01",
                "2027-08-31",
            ),
            previous: harvest(
                company_id,
                "Soja 2025/26",
                Crop::Soybean,
                "2025-09-01",
                "2026-08-31",
            ),
            foreign_harvest: harvest(
                other_company_id,
                "Soja 2026/27",
                Crop::Soybean,
                "2026-09-01",
                "2027-08-31",
            ),
        };
        let products = PgProductRepository::new(pool.clone());
        for product in [
            &seed.soybean,
            &seed.corn,
            &seed.quirera,
            &seed.diesel,
            &seed.removed,
            &seed.idle,
            &seed.foreign,
        ] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        register_harvests(
            pool,
            &[&seed.current, &seed.previous, &seed.foreign_harvest],
        )
        .await;
        seed.removed.remove();
        products
            .save(&seed.removed, &action(seed.removed.id()))
            .await
            .unwrap();

        let (marco, joao) = (Uuid::now_v7(), Uuid::now_v7());
        let current = Some(seed.current.id());
        let previous = Some(seed.previous.id());
        for (product, owner_id, harvest_id, quantity) in [
            (&seed.soybean, None, current, 60_000_000),
            (&seed.soybean, None, previous, 1_000_000),
            (&seed.soybean, None, None, 70_000),
            (&seed.soybean, Some(marco), current, 12_500_000),
            (&seed.soybean, Some(joao), current, -500_000),
            (&seed.soybean, Some(joao), previous, -9_000),
            (&seed.soybean, Some(marco), None, 0),
            (&seed.corn, Some(marco), None, -6_000),
            (&seed.quirera, Some(marco), None, -15_000),
            (&seed.diesel, None, None, 3_000_000),
            (&seed.diesel, Some(joao), None, -1_000),
            (&seed.removed, None, current, 40_000),
            (&seed.foreign, None, Some(seed.foreign_harvest.id()), 9_000),
            (
                &seed.foreign,
                Some(marco),
                Some(seed.foreign_harvest.id()),
                -3_000,
            ),
            (&seed.foreign, None, current, 5_000),
        ] {
            insert_balance(pool, product, owner_id, harvest_id, quantity).await;
        }
        seed
    }

    async fn register_harvests(pool: &PgPool, harvests: &[&Harvest]) {
        let repository = PgHarvestRepository::new(pool.clone());
        for harvest in harvests {
            repository
                .register(harvest, &action(harvest.id()))
                .await
                .unwrap();
        }
    }

    fn reader(company_id: Uuid) -> Actor {
        member(company_id, &["stock_balance:read", "harvest:read"])
    }

    fn balances_request() -> ListStockBalancesRequest {
        ListStockBalancesRequest {
            page: None,
            per_page: Some(100),
            product_id: None,
            owner_id: None,
            company_stock: false,
            harvest_id: None,
            without_harvest: false,
            category: None,
            subcategory: None,
            include_zero: false,
            negative: false,
        }
    }

    fn balance_list(pool: &PgPool) -> ListStockBalancesUseCase {
        ListStockBalancesUseCase::new(
            Arc::new(PgStockBalanceRepository::new(pool.clone())),
            Arc::new(PgProductRepository::new(pool.clone())),
            Arc::new(PgHarvestRepository::new(pool.clone())),
            Arc::new(FakePartnerDirectory::default()),
        )
    }

    async fn listed_stock(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        owner: StockOwner,
    ) -> i64 {
        balance_list(pool)
            .handle(
                &reader(company_id),
                ListStockBalancesRequest {
                    product_id: Some(product_id),
                    harvest_id,
                    without_harvest: harvest_id.is_none(),
                    ..balances_request()
                },
            )
            .await
            .unwrap()
            .data
            .iter()
            .filter(|balance| match owner {
                StockOwner::Company => balance.owner_id().is_none(),
                StockOwner::ThirdParties => balance.owner_id().is_some() && balance.quantity() > 0,
            })
            .map(|balance| balance.quantity())
            .sum()
    }

    async fn listed_harvest_ids(
        pool: &PgPool,
        company_id: Uuid,
        crop: Option<&str>,
        on: Option<NaiveDate>,
    ) -> Vec<Uuid> {
        ListHarvestsUseCase::new(Arc::new(PgHarvestRepository::new(pool.clone())))
            .handle(
                &reader(company_id),
                ListHarvestsRequest {
                    page: None,
                    per_page: Some(100),
                    crop: crop.map(str::to_string),
                    date: on,
                },
            )
            .await
            .unwrap()
            .data
            .iter()
            .map(Harvest::id)
            .collect()
    }

    fn ids(harvests: &[HarvestSummary]) -> Vec<Uuid> {
        harvests.iter().map(|harvest| harvest.id).collect()
    }

    fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
        ids.sort();
        ids
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_sums_agree_with_the_balance_list_per_product_harvest_and_owner(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let products = [
            seed.soybean.id(),
            seed.corn.id(),
            seed.quirera.id(),
            seed.diesel.id(),
            seed.removed.id(),
            seed.idle.id(),
        ];

        for harvest_id in [Some(seed.current.id()), Some(seed.previous.id()), None] {
            for owner in [StockOwner::Company, StockOwner::ThirdParties] {
                let sums = sum_stock_by_product(
                    &mut conn,
                    seed.company_id,
                    &products,
                    harvest_id,
                    owner,
                    &[],
                )
                .await
                .unwrap();

                assert_eq!(sums.len(), products.len());
                for product_id in products {
                    let listed =
                        listed_stock(&pool, seed.company_id, product_id, harvest_id, owner).await;
                    assert_eq!(sums[&product_id], listed, "{harvest_id:?} {owner:?}");
                }
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_below_zero_never_lowers_the_third_parties_sum_nor_changes_the_company_stock(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let current = Some(seed.current.id());
        let product = seed.soybean.id();

        let own = sum_stock_by_product(
            &mut conn,
            seed.company_id,
            &[product],
            current,
            StockOwner::Company,
            &[],
        )
        .await
        .unwrap();
        let third_parties = sum_stock_by_product(
            &mut conn,
            seed.company_id,
            &[product],
            current,
            StockOwner::ThirdParties,
            &[],
        )
        .await
        .unwrap();
        let without_harvest = sum_stock_by_product(
            &mut conn,
            seed.company_id,
            &[product],
            None,
            StockOwner::Company,
            &[],
        )
        .await
        .unwrap();

        assert_eq!(own[&product], 60_000_000);
        assert_eq!(third_parties[&product], 12_500_000);
        assert_eq!(without_harvest[&product], 70_000);
    }

    #[sqlx::test(migrations = false)]
    async fn an_owner_left_out_is_not_in_the_third_parties_sum_nor_changes_the_company_stock(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let (partner, other) = (Uuid::now_v7(), Uuid::now_v7());
        let current = Some(seed.current.id());
        for (owner_id, quantity) in [(partner, 300_000), (other, 20_000)] {
            insert_balance(&pool, &seed.soybean, Some(owner_id), current, quantity).await;
        }
        let mut conn = pool.acquire().await.unwrap();
        let product = seed.soybean.id();

        for (owner, left_out, expected) in [
            (StockOwner::ThirdParties, vec![], 12_820_000),
            (StockOwner::ThirdParties, vec![partner], 12_520_000),
            (StockOwner::ThirdParties, vec![partner, other], 12_500_000),
            (StockOwner::ThirdParties, vec![Uuid::now_v7()], 12_820_000),
            (StockOwner::Company, vec![partner, other], 60_000_000),
        ] {
            let sums = sum_stock_by_product(
                &mut conn,
                seed.company_id,
                &[product],
                current,
                owner,
                &left_out,
            )
            .await
            .unwrap();

            assert_eq!(sums[&product], expected, "{owner:?} {left_out:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_third_parties_sum_is_zero_when_every_partner_is_below_zero(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        for (product, harvest_id) in [
            (&seed.soybean, Some(seed.previous.id())),
            (&seed.corn, None),
            (&seed.quirera, None),
            (&seed.diesel, None),
        ] {
            let sums = sum_stock_by_product(
                &mut conn,
                seed.company_id,
                &[product.id()],
                harvest_id,
                StockOwner::ThirdParties,
                &[],
            )
            .await
            .unwrap();

            assert_eq!(sums[&product.id()], 0, "{}", product.name());
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_stock_sum_never_answers_for_another_companys_product_or_harvest(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let foreign_harvest = Some(seed.foreign_harvest.id());

        for owner in [StockOwner::Company, StockOwner::ThirdParties] {
            let foreign_product = sum_stock_by_product(
                &mut conn,
                seed.company_id,
                &[seed.foreign.id(), Uuid::now_v7()],
                foreign_harvest,
                owner,
                &[],
            )
            .await
            .unwrap();
            let own_product = sum_stock_by_product(
                &mut conn,
                seed.company_id,
                &[seed.soybean.id()],
                foreign_harvest,
                owner,
                &[],
            )
            .await
            .unwrap();

            assert!(foreign_product.is_empty());
            assert_eq!(own_product[&seed.soybean.id()], 0);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_negative_count_agrees_with_the_negative_list_and_the_partner_debts(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        for company_id in [seed.company_id, seed.foreign.company_id()] {
            let count = count_negative_partner_balances(&mut conn, company_id)
                .await
                .unwrap();
            let listed = balance_list(&pool)
                .handle(
                    &reader(company_id),
                    ListStockBalancesRequest {
                        negative: true,
                        ..balances_request()
                    },
                )
                .await
                .unwrap();
            let debts = find_negative_partner_balances(&pool, company_id, None)
                .await
                .unwrap();

            assert_eq!(count, listed.meta.total);
            assert_eq!(count, i64::try_from(debts.len()).unwrap());
        }

        let own = count_negative_partner_balances(&mut conn, seed.company_id)
            .await
            .unwrap();
        let nobody = count_negative_partner_balances(&mut conn, Uuid::now_v7())
            .await
            .unwrap();
        assert_eq!(own, 5);
        assert_eq!(nobody, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_third_party_grain_agrees_with_the_grain_balances_above_zero_per_owner(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let ana = Uuid::now_v7();
        for (product, harvest_id, quantity) in [
            (&seed.soybean, Some(seed.current.id()), 30_000),
            (&seed.soybean, Some(seed.previous.id()), -20_000),
            (&seed.soybean, None, 5_000),
            (&seed.corn, None, 7_000),
            (&seed.removed, None, 1_000),
            (&seed.diesel, None, 900),
            (&seed.quirera, None, 800),
        ] {
            insert_balance(&pool, product, Some(ana), harvest_id, quantity).await;
        }
        let mut conn = pool.acquire().await.unwrap();

        for company_id in [seed.company_id, seed.foreign.company_id()] {
            let mut expected: BTreeMap<(Uuid, Uuid), i64> = BTreeMap::new();
            for balance in find_grain_balances(&pool, company_id, None).await.unwrap() {
                if let Some(owner_id) = balance.owner_id.filter(|_| balance.quantity > 0) {
                    *expected.entry((balance.product_id, owner_id)).or_default() +=
                        balance.quantity;
                }
            }

            let found = find_third_party_grain(&mut conn, company_id).await.unwrap();

            assert_eq!(
                found
                    .iter()
                    .map(|grain| ((grain.product_id, grain.owner_id), grain.quantity))
                    .collect::<Vec<_>>(),
                expected.into_iter().collect::<Vec<_>>()
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_owner_above_zero_in_one_harvest_and_below_in_another_counts_only_the_positive(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let ana = Uuid::now_v7();
        for (harvest_id, quantity) in [
            (Some(seed.current.id()), 30_000),
            (Some(seed.previous.id()), -20_000),
            (None, 5_000),
        ] {
            insert_balance(&pool, &seed.soybean, Some(ana), harvest_id, quantity).await;
        }
        let mut conn = pool.acquire().await.unwrap();

        let found = find_third_party_grain(&mut conn, seed.company_id)
            .await
            .unwrap();
        let elsewhere = find_third_party_grain(&mut conn, seed.foreign.company_id())
            .await
            .unwrap();

        assert_eq!(found.len(), 2);
        assert!(found.contains(&ThirdPartyGrainSummary {
            product_id: seed.soybean.id(),
            owner_id: ana,
            quantity: 35_000,
        }));
        assert!(found.iter().any(|grain| grain.quantity == 12_500_000));
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_products_are_the_companys_not_removed_by_name(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        let found = find_grain_products(&mut conn, seed.company_id)
            .await
            .unwrap();
        let elsewhere = find_grain_products(&mut conn, seed.foreign.company_id())
            .await
            .unwrap();
        let nobody = find_grain_products(&mut conn, Uuid::now_v7())
            .await
            .unwrap();

        let listed: Vec<(Uuid, &str, Option<&str>, &str)> = found
            .iter()
            .map(|product| {
                (
                    product.id,
                    product.name.as_str(),
                    product.subcategory.as_deref(),
                    product.unit.as_str(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                (seed.corn.id(), "Milho", Some("corn"), "kilogram"),
                (seed.soybean.id(), "Soja", Some("soybean"), "kilogram"),
                (seed.idle.id(), "Trigo", Some("wheat"), "kilogram"),
            ]
        );
        assert_eq!(elsewhere.len(), 1);
        assert_eq!(elsewhere[0].id, seed.foreign.id());
        assert!(nobody.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_products_are_of_every_category_not_removed_by_name(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        let found = find_company_products(&mut conn, seed.company_id)
            .await
            .unwrap();
        let elsewhere = find_company_products(&mut conn, seed.foreign.company_id())
            .await
            .unwrap();
        let nobody = find_company_products(&mut conn, Uuid::now_v7())
            .await
            .unwrap();

        let listed: Vec<(Uuid, &str, &str)> = found
            .iter()
            .map(|product| (product.id, product.category.as_str(), product.unit.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                (seed.diesel.id(), "fuel", "liter"),
                (seed.corn.id(), "grain", "kilogram"),
                (seed.quirera.id(), "animal_feed", "kilogram"),
                (seed.soybean.id(), "grain", "kilogram"),
                (seed.idle.id(), "grain", "kilogram"),
            ]
        );
        assert_eq!(elsewhere.len(), 1);
        assert_eq!(elsewhere[0].id, seed.foreign.id());
        assert!(nobody.is_empty());
    }

    struct Calendar {
        company_id: Uuid,
        soybean: Harvest,
        corn_untyped: Harvest,
        corn_second: Harvest,
        corn_past: Harvest,
        foreign: Harvest,
    }

    async fn calendar(pool: &PgPool) -> Calendar {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let corn = |name: &str, starts_on: &str, ends_on: &str| {
            harvest(company_id, name, Crop::Corn, starts_on, ends_on)
        };
        let mut calendar = Calendar {
            company_id,
            soybean: harvest(
                company_id,
                "Soja 2026/27",
                Crop::Soybean,
                "2026-09-01",
                "2027-08-31",
            ),
            corn_untyped: corn("Milho 2026/27", "2026-08-01", "2027-03-31"),
            corn_second: corn("Milho safrinha 2027", "2027-01-15", "2027-07-31"),
            corn_past: corn("Milho 2025/26", "2025-08-01", "2026-03-31"),
            foreign: harvest(
                Uuid::now_v7(),
                "Milho 2026/27",
                Crop::Corn,
                "2026-08-01",
                "2027-07-31",
            ),
        };
        calendar
            .corn_second
            .change_season(Some(HarvestSeason::Second));
        let mut removed = corn("Milho removido", "2026-08-01", "2027-07-31");
        removed.change_season(Some(HarvestSeason::Third));
        register_harvests(
            pool,
            &[
                &calendar.soybean,
                &calendar.corn_untyped,
                &calendar.corn_second,
                &calendar.corn_past,
                &calendar.foreign,
                &removed,
            ],
        )
        .await;
        removed.remove();
        PgHarvestRepository::new(pool.clone())
            .save(&removed, &action(removed.id()))
            .await
            .unwrap();
        calendar
    }

    #[sqlx::test(migrations = false)]
    async fn the_harvests_by_crop_agree_with_the_harvest_list(pool: PgPool) {
        let calendar = calendar(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        let harvests = find_harvests_by_crop(&mut conn, calendar.company_id)
            .await
            .unwrap();

        assert_eq!(
            ids(&harvests),
            [
                calendar.corn_second.id(),
                calendar.corn_untyped.id(),
                calendar.corn_past.id(),
                calendar.soybean.id(),
            ]
        );
        for crop in ["corn", "soybean"] {
            let of_crop: Vec<Uuid> = harvests
                .iter()
                .filter(|harvest| harvest.crop == crop)
                .map(|harvest| harvest.id)
                .collect();
            let listed = listed_harvest_ids(&pool, calendar.company_id, Some(crop), None).await;
            assert_eq!(of_crop, listed);
        }
        assert_eq!(harvests[0].season.as_deref(), Some("second"));
        assert_eq!(harvests[1].season, None);
        assert_eq!(harvests[1].starts_on, date("2026-08-01"));
        assert_eq!(harvests[1].ends_on, date("2027-03-31"));
    }

    #[sqlx::test(migrations = false)]
    async fn the_current_harvests_agree_with_the_harvest_list_on_the_date(pool: PgPool) {
        let calendar = calendar(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        for (crop, on) in [
            ("corn", "2026-07-31"),
            ("corn", "2026-08-01"),
            ("corn", "2027-01-14"),
            ("corn", "2027-01-15"),
            ("corn", "2027-03-31"),
            ("corn", "2027-04-01"),
            ("corn", "2027-08-01"),
            ("soybean", "2027-02-01"),
            ("wheat", "2027-02-01"),
        ] {
            let current = find_current_harvests(
                &mut conn,
                calendar.company_id,
                crop,
                date(on),
                CurrentHarvestSeason::Any,
            )
            .await
            .unwrap();
            let listed =
                listed_harvest_ids(&pool, calendar.company_id, Some(crop), Some(date(on))).await;

            assert_eq!(sorted(ids(&current)), sorted(listed), "{crop} {on}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_current_harvests_of_a_crop_come_by_start_and_split_by_type(pool: PgPool) {
        let calendar = calendar(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let mut found = Vec::new();

        for season in [
            CurrentHarvestSeason::Any,
            CurrentHarvestSeason::Untyped,
            CurrentHarvestSeason::Typed("second"),
            CurrentHarvestSeason::Typed("first"),
        ] {
            let harvests = find_current_harvests(
                &mut conn,
                calendar.company_id,
                "corn",
                date("2027-02-01"),
                season,
            )
            .await
            .unwrap();
            found.push(ids(&harvests));
        }

        let (untyped, second) = (calendar.corn_untyped.id(), calendar.corn_second.id());
        assert_eq!(
            found,
            [vec![untyped, second], vec![untyped], vec![second], vec![]]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_harvest_queries_never_answer_another_companys_harvest(pool: PgPool) {
        let calendar = calendar(&pool).await;
        let mut conn = pool.acquire().await.unwrap();

        let all = find_harvests_by_crop(&mut conn, calendar.foreign.company_id())
            .await
            .unwrap();
        let current = find_current_harvests(
            &mut conn,
            calendar.foreign.company_id(),
            "corn",
            date("2027-02-01"),
            CurrentHarvestSeason::Any,
        )
        .await
        .unwrap();
        let nobody = find_harvests_by_crop(&mut conn, Uuid::now_v7())
            .await
            .unwrap();

        assert_eq!(ids(&all), [calendar.foreign.id()]);
        assert_eq!(ids(&current), [calendar.foreign.id()]);
        assert!(nobody.is_empty());
    }

    async fn executions(conn: &mut PgConnection) -> i64 {
        let count = sqlx::query_scalar(
            "SELECT COALESCE(sum(generic_plans + custom_plans), 0)::bigint
             FROM pg_prepared_statements WHERE statement LIKE '%inventory.%'",
        )
        .persistent(false)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
        conn.clear_cached_statements().await.unwrap();
        count
    }

    #[sqlx::test(migrations = false)]
    async fn each_query_is_one_statement_on_the_read_only_snapshot_it_is_given(pool: PgPool) {
        let seed = seed(&pool).await;
        let company_id = seed.company_id;
        let products = [seed.soybean.id(), seed.corn.id()];
        let today = date("2026-12-01");
        let mut conn = pool.acquire().await.unwrap();
        let mut snapshot = conn
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .await
            .unwrap();
        sqlx::query("SELECT set_config('statement_timeout', '7000', true)")
            .execute(&mut *snapshot)
            .await
            .unwrap();
        snapshot.clear_cached_statements().await.unwrap();

        let mut counts = Vec::new();
        sum_stock_by_product(
            &mut snapshot,
            company_id,
            &products,
            None,
            StockOwner::Company,
            &[],
        )
        .await
        .unwrap();
        counts.push(executions(&mut snapshot).await);
        count_negative_partner_balances(&mut snapshot, company_id)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_harvests_by_crop(&mut snapshot, company_id)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        for season in [
            CurrentHarvestSeason::Any,
            CurrentHarvestSeason::Untyped,
            CurrentHarvestSeason::Typed("first"),
        ] {
            find_current_harvests(&mut snapshot, company_id, "soybean", today, season)
                .await
                .unwrap();
            counts.push(executions(&mut snapshot).await);
        }
        find_products(&mut *snapshot, company_id, &products)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_harvests_on(&mut *snapshot, company_id, products[0], today)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_harvests(&mut *snapshot, company_id, &[seed.current.id()])
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_third_party_grain(&mut snapshot, company_id)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_grain_products(&mut snapshot, company_id)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);
        find_company_products(&mut snapshot, company_id)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);

        let timeout: String = sqlx::query_scalar("SHOW statement_timeout")
            .fetch_one(&mut *snapshot)
            .await
            .unwrap();
        assert_eq!(counts, [1; 12]);
        assert_eq!(timeout, "7s");
    }
}
