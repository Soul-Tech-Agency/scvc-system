use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainStockSummary {
    pub product_id: Uuid,
    pub product: String,
    pub harvest: Option<(Uuid, String)>,
    pub quantity: i64,
}

type GrainStockRow = (Uuid, String, Option<Uuid>, Option<String>, i64);

type HarvestRow = (Uuid, String, String, Option<String>, NaiveDate, NaiveDate);

pub(super) type ProductRow = (Uuid, String, String, Option<String>, String, Option<i64>);

macro_rules! company_products {
    ($category:literal) => {
        concat!(
            "SELECT id, name, category, subcategory, unit, package_grams
             FROM inventory.products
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

/// The balances now and, taken from them, every later change, dated by the movement a reversal
/// undoes. The movement is found by its id alone: a transfer from another company carries that
/// company's id, and only the line has this one's.
macro_rules! held_before_each_end {
    ($owner:literal, $answer:literal) => {
        concat!(
            "WITH changes AS (
       SELECT b.owner_id, b.harvest_id, cardinality($4::timestamptz[]) AS ends_passed, b.quantity
       FROM inventory.stock_balances b
       WHERE b.company_id = $1 AND b.product_id = $2 AND ($3::uuid IS NULL OR b.harvest_id = $3)
         AND b.",
            $owner,
            "
       UNION ALL
       SELECT l.owner_id, l.harvest_id,
              width_bucket(COALESCE(undone.occurred_at, m.occurred_at), $4::timestamptz[]),
              -l.quantity
       FROM inventory.movement_lines l
       JOIN inventory.movements m ON m.id = l.movement_id AND m.occurred_at >= ($4::timestamptz[])[1]
       LEFT JOIN inventory.movements undone ON m.kind = 'reversal' AND undone.id = m.origin_id
       WHERE l.company_id = $1 AND l.product_id = $2 AND ($3::uuid IS NULL OR l.harvest_id = $3)
         AND l.",
            $owner,
            "
     ), held AS (
       SELECT owner_id, harvest_id, ends_passed, SUM(quantity) AS quantity
       FROM changes GROUP BY 1, 2, 3
     )
     ",
            $answer
        )
    };
}

const OWN_STOCK_BY_MONTH: &str = held_before_each_end!(
    "owner_id IS NULL",
    "SELECT COALESCE(SUM(held.quantity), 0)::bigint
     FROM generate_series(1, cardinality($4::timestamptz[])) AS month
     LEFT JOIN held ON held.ends_passed >= month
     GROUP BY month
     ORDER BY month"
);

const THIRD_PARTY_STOCK_BY_MONTH: &str = held_before_each_end!(
    "owner_id IS NOT NULL AND owner_id <> ALL($5::uuid[])",
    "SELECT COALESCE(SUM(above_zero.quantity), 0)::bigint
     FROM generate_series(1, cardinality($4::timestamptz[])) AS number
     LEFT JOIN (
       SELECT month, SUM(held.quantity) AS quantity
       FROM generate_series(1, cardinality($4::timestamptz[])) AS month
       JOIN held ON held.ends_passed >= month
       GROUP BY month, held.owner_id, held.harvest_id
       HAVING SUM(held.quantity) > 0
     ) above_zero ON above_zero.month = number
     GROUP BY number
     ORDER BY number"
);

/// The company's own stock of a product just before each of `ends`, in one harvest or, with
/// `None`, in every harvest and in none.
pub async fn find_own_stock_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    ends: &[DateTime<Utc>],
) -> Result<Vec<i64>, RepositoryError> {
    Ok(sqlx::query_scalar(OWN_STOCK_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(harvest_id)
        .bind(ends)
        .fetch_all(conn)
        .await?)
}

/// The same of the partners: only what was above zero in each owner and harvest at that moment,
/// without the owners in `left_out`.
pub async fn find_third_party_stock_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    ends: &[DateTime<Utc>],
    left_out: &[Uuid],
) -> Result<Vec<i64>, RepositoryError> {
    Ok(sqlx::query_scalar(THIRD_PARTY_STOCK_BY_MONTH)
        .persistent(false)
        .bind(company_id)
        .bind(product_id)
        .bind(harvest_id)
        .bind(ends)
        .bind(left_out)
        .fetch_all(conn)
        .await?)
}

/// The grams lost from the company's own stock in each month with a loss that stands. A loss that
/// was reversed is in no month.
pub async fn find_losses_by_month(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<(NaiveDate, i64)>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT date_trunc('month', m.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date,
                (-SUM(l.quantity))::bigint
         FROM inventory.movements m
         JOIN inventory.movement_lines l ON l.movement_id = m.id AND l.company_id = m.company_id
         WHERE m.company_id = $1 AND m.kind = 'loss'
           AND m.occurred_at >= ($4::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND m.occurred_at < ($5::date::timestamp AT TIME ZONE 'America/Sao_Paulo')
           AND l.product_id = $2 AND l.owner_id IS NULL
           AND ($3::uuid IS NULL OR l.harvest_id = $3)
           AND NOT EXISTS (
             SELECT 1 FROM inventory.movements undo
             WHERE undo.origin = 'reversal' AND undo.origin_id = m.id
           )
         GROUP BY 1
         ORDER BY 1",
    )
    .persistent(false)
    .bind(company_id)
    .bind(product_id)
    .bind(harvest_id)
    .bind(from)
    .bind(until)
    .fetch_all(conn)
    .await?)
}

/// The company's own stock now of each grain product not removed, by harvest, without the empty
/// ones.
pub async fn find_grain_stock(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<GrainStockSummary>, RepositoryError> {
    let rows: Vec<GrainStockRow> = sqlx::query_as(
        "SELECT p.id, p.name, h.id, h.name, b.quantity
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         LEFT JOIN inventory.harvests h ON h.id = b.harvest_id AND h.company_id = b.company_id
         WHERE b.company_id = $1 AND b.owner_id IS NULL AND b.quantity <> 0
           AND p.category = 'grain' AND p.deleted_at IS NULL
         ORDER BY p.id, h.id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(product_id, product, harvest_id, harvest, quantity)| GrainStockSummary {
                product_id,
                product,
                harvest: harvest_id.zip(harvest),
                quantity,
            },
        )
        .collect())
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

/// The balances below zero that warn: the partners' and the company's own, as the list the notice
/// opens, without the partners' of `closed_harvest_ids`.
pub async fn count_negative_partner_balances(
    conn: &mut PgConnection,
    company_id: Uuid,
    closed_harvest_ids: &[Uuid],
) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT count(*)
         FROM inventory.stock_balances b
         JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1 AND b.quantity < 0
           AND (b.harvest_id IS NULL OR b.owner_id IS NULL OR b.harvest_id <> ALL($2::uuid[]))",
    )
    .bind(company_id)
    .bind(closed_harvest_ids)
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

/// Those of these movements that have a reversal.
pub async fn find_reversed_movements(
    conn: &mut PgConnection,
    company_id: Uuid,
    movement_ids: &[Uuid],
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT origin_id FROM inventory.movements
         WHERE company_id = $1 AND origin = 'reversal' AND origin_id = ANY($2)",
    )
    .persistent(false)
    .bind(company_id)
    .bind(movement_ids)
    .fetch_all(conn)
    .await?)
}

/// The ids of a crop's harvests, the removed ones too: what was recorded in them still counts.
pub async fn find_harvest_ids_of_crop(
    conn: &mut PgConnection,
    company_id: Uuid,
    crop: &str,
) -> Result<Vec<Uuid>, RepositoryError> {
    Ok(
        sqlx::query_scalar("SELECT id FROM inventory.harvests WHERE company_id = $1 AND crop = $2")
            .persistent(false)
            .bind(company_id)
            .bind(crop)
            .fetch_all(conn)
            .await?,
    )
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

pub(super) fn product_summary(
    (id, name, category, subcategory, unit, package_grams): ProductRow,
) -> ProductSummary {
    ProductSummary {
        id,
        name,
        category,
        subcategory,
        unit,
        package_grams,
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
    use shared_kernel::value_objects::MovementKind;
    use sqlx::{Connection, PgPool};

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{date, diesel, harvest, member, soybean};
    use crate::application::usecases::harvest::list::{ListHarvestsRequest, ListHarvestsUseCase};
    use crate::application::usecases::movement::list::{
        ListMovementsRequest, ListMovementsUseCase,
    };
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
    use crate::infra::database::movement_repository::PgMovementRepository;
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

        let (magno, joao) = (Uuid::now_v7(), Uuid::now_v7());
        let current = Some(seed.current.id());
        let previous = Some(seed.previous.id());
        for (product, owner_id, harvest_id, quantity) in [
            (&seed.soybean, None, current, 60_000_000),
            (&seed.soybean, None, previous, 1_000_000),
            (&seed.soybean, None, None, 70_000),
            (&seed.soybean, Some(magno), current, 12_500_000),
            (&seed.soybean, Some(joao), current, -500_000),
            (&seed.soybean, Some(joao), previous, -9_000),
            (&seed.soybean, Some(magno), None, 0),
            (&seed.corn, Some(magno), None, -6_000),
            (&seed.quirera, Some(magno), None, -15_000),
            (&seed.diesel, None, None, 3_000_000),
            (&seed.diesel, Some(joao), None, -1_000),
            (&seed.removed, None, current, 40_000),
            (&seed.foreign, None, Some(seed.foreign_harvest.id()), 9_000),
            (
                &seed.foreign,
                Some(magno),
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
            exclude_closed_harvests: false,
            exclude_dismissed: false,
        }
    }

    fn balance_list(pool: &PgPool) -> ListStockBalancesUseCase {
        balance_list_with(pool, FakeHarvestClosingDirectory::default())
    }

    fn balance_list_with(
        pool: &PgPool,
        closings: FakeHarvestClosingDirectory,
    ) -> ListStockBalancesUseCase {
        ListStockBalancesUseCase::new(
            Arc::new(PgStockBalanceRepository::new(pool.clone())),
            Arc::new(PgProductRepository::new(pool.clone())),
            Arc::new(PgHarvestRepository::new(pool.clone())),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(closings),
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
        insert_balance(&pool, &seed.corn, None, None, -2_000).await;
        let mut conn = pool.acquire().await.unwrap();

        for (company_id, of_the_company) in [(seed.company_id, 1), (seed.foreign.company_id(), 0)] {
            let count = count_negative_partner_balances(&mut conn, company_id, &[])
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
            assert_eq!(count, i64::try_from(debts.len()).unwrap() + of_the_company);
        }

        let own = count_negative_partner_balances(&mut conn, seed.company_id, &[])
            .await
            .unwrap();
        let nobody = count_negative_partner_balances(&mut conn, Uuid::now_v7(), &[])
            .await
            .unwrap();
        assert_eq!(own, 6);
        assert_eq!(nobody, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_companys_stock_below_zero_keeps_its_sign_in_every_sum_and_month(pool: PgPool) {
        let seed = seed(&pool).await;
        insert_balance(&pool, &seed.corn, None, None, -2_000).await;
        let mut conn = pool.acquire().await.unwrap();
        let corn = seed.corn.id();

        let sum = sum_stock_by_product(
            &mut conn,
            seed.company_id,
            &[corn],
            None,
            StockOwner::Company,
            &[],
        )
        .await
        .unwrap();
        let stock = find_grain_stock(&mut conn, seed.company_id).await.unwrap();

        assert_eq!(sum[&corn], -2_000);
        assert!(
            stock
                .iter()
                .any(|entry| entry.product_id == corn && entry.quantity == -2_000)
        );
        assert_eq!(
            own_months(&pool, &seed.corn, None, &autumn()).await,
            [-2_000; 4]
        );
        assert_eq!(
            third_party_months(&pool, &seed.corn, None, &autumn(), &[]).await,
            [0; 4]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_closed_harvest_takes_only_the_partners_out_of_the_count_and_of_the_list(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let (current, previous) = (seed.current.id(), seed.previous.id());
        insert_balance(&pool, &seed.removed, None, Some(previous), -8_000).await;

        for (closed, expected) in [
            (vec![], 6),
            (vec![current], 5),
            (vec![current, previous], 4),
        ] {
            let count = count_negative_partner_balances(&mut conn, seed.company_id, &closed)
                .await
                .unwrap();
            let closings = closed
                .iter()
                .fold(FakeHarvestClosingDirectory::default(), |closings, id| {
                    closings.closed(seed.company_id, *id)
                });
            let usecase = balance_list_with(&pool, closings);
            let mut listed = Vec::new();
            for page in [1, 2] {
                let answer = usecase
                    .handle(
                        &reader(seed.company_id),
                        ListStockBalancesRequest {
                            page: Some(page),
                            per_page: Some(3),
                            negative: true,
                            exclude_closed_harvests: true,
                            ..balances_request()
                        },
                    )
                    .await
                    .unwrap();
                assert_eq!(answer.meta.total, expected);
                listed.extend(answer.data);
            }

            assert_eq!(count, expected);
            assert_eq!(i64::try_from(listed.len()).unwrap(), expected);
            assert!(listed.iter().all(|balance| {
                balance.owner_id().is_none()
                    || balance.harvest_id().is_none_or(|id| !closed.contains(&id))
            }));
        }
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

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    struct Moved<'a> {
        by: Uuid,
        kind: &'a str,
        undoes: Option<Uuid>,
        on: &'a str,
    }

    async fn insert_movement(
        pool: &PgPool,
        moved: Moved<'_>,
        lines: &[(&Product, Option<Uuid>, Option<Uuid>, i64)],
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, reason, occurred_at, created_at)
             VALUES ($1, $2, $3, CASE WHEN $4::uuid IS NULL THEN 'manual' ELSE 'reversal' END,
                     $4, 'Teste', $5, now())",
        )
        .bind(id)
        .bind(moved.by)
        .bind(moved.kind)
        .bind(moved.undoes)
        .bind(at(moved.on))
        .execute(pool)
        .await
        .unwrap();
        for (line, (product, owner_id, harvest_id, quantity)) in (1_i16..).zip(lines) {
            sqlx::query(
                "INSERT INTO inventory.movement_lines
                   (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 0)",
            )
            .bind(id)
            .bind(line)
            .bind(product.company_id())
            .bind(product.id())
            .bind(owner_id)
            .bind(harvest_id)
            .bind(quantity)
            .execute(pool)
            .await
            .unwrap();
        }
        id
    }

    async fn balances_of_the_lines(pool: &PgPool) {
        sqlx::raw_sql(
            "DELETE FROM inventory.stock_balances;
             INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             SELECT company_id, product_id, owner_id, harvest_id, SUM(quantity), 0
             FROM inventory.movement_lines GROUP BY 1, 2, 3, 4",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn own_months(
        pool: &PgPool,
        product: &Product,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
    ) -> Vec<i64> {
        let mut conn = pool.acquire().await.unwrap();
        let company_id = product.company_id();
        find_own_stock_by_month(&mut conn, company_id, product.id(), harvest_id, ends)
            .await
            .unwrap()
    }

    async fn third_party_months(
        pool: &PgPool,
        product: &Product,
        harvest_id: Option<Uuid>,
        ends: &[DateTime<Utc>],
        left_out: &[Uuid],
    ) -> Vec<i64> {
        let mut conn = pool.acquire().await.unwrap();
        let company_id = product.company_id();
        find_third_party_stock_by_month(
            &mut conn,
            company_id,
            product.id(),
            harvest_id,
            ends,
            left_out,
        )
        .await
        .unwrap()
    }

    fn autumn() -> [DateTime<Utc>; 4] {
        [
            "2026-09-01T03:00:00Z",
            "2026-10-01T03:00:00Z",
            "2026-11-01T03:00:00Z",
            "2026-12-01T03:00:00Z",
        ]
        .map(at)
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_leaves_the_month_of_what_it_undoes_and_the_month_turns_in_brasilia(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let soybean = &seed.soybean;
        let entry = |on| Moved {
            by: seed.company_id,
            kind: "entry",
            undoes: None,
            on,
        };
        insert_movement(
            &pool,
            entry("2026-09-10T12:00:00Z"),
            &[(soybean, None, None, 1_000)],
        )
        .await;
        let undone = insert_movement(
            &pool,
            entry("2026-10-10T12:00:00Z"),
            &[(soybean, None, None, 300)],
        )
        .await;
        let reversal = Moved {
            by: seed.company_id,
            kind: "reversal",
            undoes: Some(undone),
            on: "2026-11-05T12:00:00Z",
        };
        insert_movement(&pool, reversal, &[(soybean, None, None, -300)]).await;
        insert_movement(
            &pool,
            entry("2026-10-10T12:00:00Z"),
            &[(soybean, None, None, 280)],
        )
        .await;
        balances_of_the_lines(&pool).await;
        assert_eq!(
            own_months(&pool, soybean, None, &autumn()).await,
            [0, 1_000, 1_280, 1_280]
        );

        insert_movement(
            &pool,
            entry("2026-11-01T02:30:00Z"),
            &[(soybean, None, None, 7)],
        )
        .await;
        insert_movement(
            &pool,
            entry("2026-11-01T03:00:00Z"),
            &[(soybean, None, None, 20)],
        )
        .await;
        balances_of_the_lines(&pool).await;
        assert_eq!(
            own_months(&pool, soybean, None, &autumn()).await,
            [0, 1_000, 1_287, 1_307]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_below_zero_lowers_no_month_and_an_owner_left_out_is_in_none(pool: PgPool) {
        let seed = seed(&pool).await;
        let soybean = &seed.soybean;
        let (above, below, shareholder) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let current = Some(seed.current.id());
        for (owner_id, on, quantity) in [
            (above, "2026-10-05T12:00:00Z", 800),
            (below, "2026-10-06T12:00:00Z", -200),
            (shareholder, "2026-09-06T12:00:00Z", 5_000),
            (below, "2026-11-06T12:00:00Z", 500),
        ] {
            let moved = Moved {
                by: seed.company_id,
                kind: "entry",
                undoes: None,
                on,
            };
            insert_movement(
                &pool,
                moved,
                &[(soybean, Some(owner_id), current, quantity)],
            )
            .await;
        }
        balances_of_the_lines(&pool).await;

        for harvest_id in [None, current] {
            let months =
                third_party_months(&pool, soybean, harvest_id, &autumn(), &[shareholder]).await;
            assert_eq!(months, [0, 0, 800, 1_100]);
        }
        let previous = Some(seed.previous.id());
        assert_eq!(
            third_party_months(&pool, soybean, previous, &autumn(), &[]).await,
            [0; 4]
        );
        assert_eq!(own_months(&pool, soybean, None, &autumn()).await, [0; 4]);

        insert_balance(&pool, soybean, None, current, 70).await;
        assert_eq!(
            third_party_months(&pool, soybean, None, &autumn(), &[]).await,
            [0, 5_000, 5_800, 6_100],
            "the company's own grain is of no partner, also without a sócio"
        );
    }

    async fn losses(
        pool: &PgPool,
        product: &Product,
        harvest_id: Option<Uuid>,
    ) -> Vec<(NaiveDate, i64)> {
        let mut conn = pool.acquire().await.unwrap();
        let (from, until) = (date("2026-10-01"), date("2027-01-01"));
        let company_id = product.company_id();
        find_losses_by_month(&mut conn, company_id, product.id(), harvest_id, from, until)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_losses_of_each_month_are_the_ones_of_the_movement_list_that_stand(pool: PgPool) {
        let seed = seed(&pool).await;
        let (soybean, current) = (&seed.soybean, Some(seed.current.id()));
        let partner = Some(Uuid::now_v7());
        let moved = |kind, undoes, on| Moved {
            by: seed.company_id,
            kind,
            undoes,
            on,
        };
        let mut undone = Uuid::nil();
        for (kind, on, product, owner_id, harvest_id, quantity) in [
            ("loss", "2026-10-01T03:00:00Z", soybean, None, current, -100),
            ("loss", "2026-11-01T02:30:00Z", soybean, None, None, -20),
            ("loss", "2026-11-01T03:00:00Z", soybean, None, current, -3),
            ("loss", "2026-12-31T12:00:00Z", soybean, None, current, -7),
            (
                "loss",
                "2026-10-01T02:59:59Z",
                soybean,
                None,
                current,
                -9_000,
            ),
            (
                "loss",
                "2027-01-01T03:00:00Z",
                soybean,
                None,
                current,
                -9_000,
            ),
            (
                "loss",
                "2026-11-05T12:00:00Z",
                soybean,
                partner,
                current,
                -9_000,
            ),
            (
                "loss",
                "2026-11-05T12:00:00Z",
                &seed.corn,
                None,
                None,
                -9_000,
            ),
            (
                "exit",
                "2026-11-05T12:00:00Z",
                soybean,
                None,
                current,
                -9_000,
            ),
            (
                "adjustment",
                "2026-11-05T12:00:00Z",
                soybean,
                None,
                current,
                -9_000,
            ),
            ("loss", "2026-11-06T12:00:00Z", soybean, None, current, -500),
        ] {
            let line = (product, owner_id, harvest_id, quantity);
            undone = insert_movement(&pool, moved(kind, None, on), &[line]).await;
        }
        let reversal = moved("reversal", Some(undone), "2026-12-05T12:00:00Z");
        insert_movement(&pool, reversal, &[(soybean, None, current, 500)]).await;
        let foreign = Moved {
            by: seed.foreign.company_id(),
            kind: "loss",
            undoes: None,
            on: "2026-11-05T12:00:00Z",
        };
        insert_movement(&pool, foreign, &[(&seed.foreign, None, None, -9_000)]).await;

        let found = losses(&pool, soybean, None).await;

        assert_eq!(
            found,
            [
                (date("2026-10-01"), 120),
                (date("2026-11-01"), 3),
                (date("2026-12-01"), 7)
            ]
        );
        assert_eq!(losses(&pool, soybean, current).await[0].1, 100);
        assert_eq!(losses(&pool, &seed.foreign, None).await.len(), 1);
        for (month, lost) in found {
            let start = at(&format!("{month}T03:00:00Z"));
            let end = start.checked_add_months(chrono::Months::new(1)).unwrap();
            let listed = ListMovementsUseCase::new(
                Arc::new(PgMovementRepository::with_open_months(pool.clone())),
                Arc::new(PgProductRepository::new(pool.clone())),
                Arc::new(PgHarvestRepository::new(pool.clone())),
                Arc::new(FakePartnerDirectory::default()),
                Arc::new(FakeCompanyDirectory::default()),
            )
            .handle(
                &member(seed.company_id, &["movement:read"]),
                ListMovementsRequest {
                    page: None,
                    per_page: Some(100),
                    product_id: Some(soybean.id()),
                    owner_id: None,
                    company_stock: true,
                    harvest_id: None,
                    without_harvest: false,
                    kind: Some(MovementKind::Loss),
                    used_in_harvest_id: None,
                    origin: None,
                    origin_id: None,
                    from: Some(start),
                    to: Some(end - chrono::Duration::microseconds(1)),
                },
            )
            .await
            .unwrap()
            .data;
            let standing = listed.iter().filter(|loss| loss.reversed_by_id().is_none());
            let listed: i64 = standing.map(|loss| loss.first_line().quantity()).sum();
            assert_eq!(lost, -listed, "{month}");
        }
    }

    async fn ledger(pool: &PgPool, seed: &Seed) -> Uuid {
        let owners = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let opening = Moved {
            by: seed.foreign.company_id(),
            kind: "entry",
            undoes: None,
            on: "2026-01-02T12:00:00Z",
        };
        let foreign_harvest = Some(seed.foreign_harvest.id());
        insert_movement(
            pool,
            opening,
            &[(&seed.foreign, None, foreign_harvest, 50_000)],
        )
        .await;
        for index in 0..180_i64 {
            let day = at("2026-01-03T12:00:00Z") + chrono::Duration::days(index * 2);
            let on = day.to_rfc3339();
            let owner_id = owners.get((index % 5) as usize).copied();
            let harvest_id =
                [Some(seed.current.id()), Some(seed.previous.id()), None][(index % 3) as usize];
            let quantity = if index % 4 == 1 { -1 } else { 1 } * (1_000 + index * 37 % 900);
            let moved = |kind, undoes, on| Moved {
                by: seed.company_id,
                kind,
                undoes,
                on,
            };
            let line = (&seed.soybean, owner_id, harvest_id, quantity);
            let id = insert_movement(
                pool,
                moved(if quantity < 0 { "exit" } else { "entry" }, None, &on),
                &[line],
            )
            .await;
            if index % 9 == 0 {
                let later = (day + chrono::Duration::days(45)).to_rfc3339();
                let line = (&seed.soybean, owner_id, harvest_id, -quantity);
                insert_movement(pool, moved("reversal", Some(id), &later), &[line]).await;
            }
            if index % 10 == 0 {
                let sent = Moved {
                    by: seed.foreign.company_id(),
                    kind: "transfer",
                    undoes: None,
                    on: &on,
                };
                insert_movement(
                    pool,
                    sent,
                    &[
                        (&seed.foreign, None, foreign_harvest, -500),
                        (&seed.soybean, None, harvest_id, 500),
                    ],
                )
                .await;
            }
        }
        balances_of_the_lines(pool).await;
        owners[0]
    }

    async fn moved_before(
        pool: &PgPool,
        product: &Product,
        harvest_id: Option<Uuid>,
        end: DateTime<Utc>,
    ) -> Vec<(Option<Uuid>, i64)> {
        sqlx::query_as(
            "SELECT l.owner_id, SUM(l.quantity)::bigint
             FROM inventory.movement_lines l
             JOIN inventory.movements m ON m.id = l.movement_id
             WHERE l.company_id = $1 AND l.product_id = $2
               AND ($3::uuid IS NULL OR l.harvest_id = $3)
               AND $4 > (SELECT o.occurred_at FROM inventory.movements o
                         WHERE o.id = CASE WHEN m.origin = 'reversal' THEN m.origin_id ELSE m.id END)
             GROUP BY l.owner_id, l.harvest_id",
        )
        .bind(product.company_id())
        .bind(product.id())
        .bind(harvest_id)
        .bind(end)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn each_month_is_what_had_moved_by_its_end_and_the_last_is_the_balance_list(
        pool: PgPool,
    ) {
        let seed = seed(&pool).await;
        let shareholder = ledger(&pool, &seed).await;
        let ends: Vec<DateTime<Utc>> = (4..16)
            .map(|month| {
                at("2026-01-01T03:00:00Z")
                    .checked_add_months(chrono::Months::new(month))
                    .unwrap()
            })
            .collect();

        for (product, harvest_id) in [
            (&seed.soybean, None),
            (&seed.soybean, Some(seed.current.id())),
            (&seed.soybean, Some(seed.previous.id())),
            (&seed.foreign, None),
        ] {
            let own = own_months(&pool, product, harvest_id, &ends).await;
            let third = third_party_months(&pool, product, harvest_id, &ends, &[shareholder]).await;
            for (index, end) in ends.iter().enumerate() {
                let moved = moved_before(&pool, product, harvest_id, *end).await;
                let sum = |counts: &dyn Fn(Option<Uuid>, i64) -> bool| -> i64 {
                    let counted = moved.iter().filter(|(owner, held)| counts(*owner, *held));
                    counted.map(|(_, held)| held).sum()
                };
                assert_eq!(own[index], sum(&|owner, _| owner.is_none()), "{end}");
                assert_eq!(
                    third[index],
                    sum(&|owner, held| owner.is_some_and(|id| id != shareholder) && held > 0),
                    "{end}"
                );
            }
        }

        let harvests = [Some(seed.current.id()), Some(seed.previous.id()), None];
        let mut listed = (0, 0);
        for harvest_id in harvests {
            let list = async |owner| {
                listed_stock(&pool, seed.company_id, seed.soybean.id(), harvest_id, owner).await
            };
            let own = list(StockOwner::Company).await;
            let third_parties = list(StockOwner::ThirdParties).await;
            listed = (listed.0 + own, listed.1 + third_parties);
            if harvest_id.is_some() {
                let months = own_months(&pool, &seed.soybean, harvest_id, &ends).await;
                assert_eq!(months.last(), Some(&own));
            }
        }
        let own = own_months(&pool, &seed.soybean, None, &ends).await;
        let third = third_party_months(&pool, &seed.soybean, None, &ends, &[]).await;
        assert_eq!(
            (own.last(), third.last()),
            (Some(&listed.0), Some(&listed.1))
        );
        assert!(own.iter().any(|month| Some(month) != own.last()));
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_stock_is_the_balance_list_of_the_companys_own_by_harvest(pool: PgPool) {
        let seed = seed(&pool).await;
        insert_balance(&pool, &seed.corn, None, None, 40).await;
        insert_balance(&pool, &seed.idle, None, None, 0).await;
        let mut conn = pool.acquire().await.unwrap();

        let stock = find_grain_stock(&mut conn, seed.company_id).await.unwrap();

        assert_eq!(stock.len(), 4);
        for entry in &stock {
            let harvest_id = entry.harvest.as_ref().map(|(id, _)| *id);
            let listed = listed_stock(
                &pool,
                seed.company_id,
                entry.product_id,
                harvest_id,
                StockOwner::Company,
            )
            .await;
            assert_eq!(entry.quantity, listed);
        }
        let mut soybean: Vec<(Option<&str>, i64)> = stock
            .iter()
            .filter(|entry| entry.product_id == seed.soybean.id())
            .map(|entry| {
                (
                    entry.harvest.as_ref().map(|(_, name)| name.as_str()),
                    entry.quantity,
                )
            })
            .collect();
        soybean.sort();
        assert_eq!(
            soybean,
            [
                (None, 70_000),
                (Some("Soja 2025/26"), 1_000_000),
                (Some("Soja 2026/27"), 60_000_000)
            ]
        );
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
        count_negative_partner_balances(&mut snapshot, company_id, &[])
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
        find_grain_stock(&mut snapshot, company_id).await.unwrap();
        counts.push(executions(&mut snapshot).await);
        let ends = [at("2026-12-01T03:00:00Z")];
        find_own_stock_by_month(&mut snapshot, company_id, products[0], None, &ends)
            .await
            .unwrap();
        find_third_party_stock_by_month(&mut snapshot, company_id, products[0], None, &ends, &[])
            .await
            .unwrap();
        find_losses_by_month(&mut snapshot, company_id, products[0], None, today, today)
            .await
            .unwrap();
        counts.push(executions(&mut snapshot).await);

        let timeout: String = sqlx::query_scalar("SHOW statement_timeout")
            .fetch_one(&mut *snapshot)
            .await
            .unwrap();
        assert_eq!(counts[..13], [1; 13]);
        assert_eq!(counts[13], 0);
        assert_eq!(timeout, "7s");
    }

    #[sqlx::test(migrations = false)]
    async fn the_harvests_of_a_crop_keep_the_removed_ones_and_no_other_companys(pool: PgPool) {
        let seed = seed(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        let every: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory.harvests WHERE company_id = $1 AND crop = 'soybean' ORDER BY id",
        )
        .bind(seed.company_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE inventory.harvests SET deleted_at = now() WHERE id = $1")
            .bind(seed.current.id())
            .execute(&pool)
            .await
            .unwrap();

        let mut found = find_harvest_ids_of_crop(&mut conn, seed.company_id, "soybean")
            .await
            .unwrap();
        let elsewhere = find_harvest_ids_of_crop(&mut conn, Uuid::now_v7(), "soybean")
            .await
            .unwrap();

        found.sort_unstable();
        assert!(found.contains(&seed.current.id()));
        assert_eq!(found, every);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn only_the_movements_with_a_reversal_of_the_company_are_reversed(pool: PgPool) {
        let seed = seed(&pool).await;
        let on = "2026-11-05T12:00:00Z";
        let moved = |kind, undoes| Moved {
            by: seed.company_id,
            kind,
            undoes,
            on,
        };
        let soybean = &seed.soybean;
        let exit = insert_movement(&pool, moved("exit", None), &[(soybean, None, None, -9)]).await;
        let kept = insert_movement(&pool, moved("exit", None), &[(soybean, None, None, -9)]).await;
        let undoing = moved("reversal", Some(exit));
        insert_movement(&pool, undoing, &[(soybean, None, None, 9)]).await;
        let mut conn = pool.acquire().await.unwrap();

        let asked = [exit, kept, Uuid::now_v7()];
        let found = find_reversed_movements(&mut conn, seed.company_id, &asked)
            .await
            .unwrap();
        let elsewhere = find_reversed_movements(&mut conn, Uuid::now_v7(), &asked)
            .await
            .unwrap();

        assert_eq!(found, [exit]);
        assert!(elsewhere.is_empty());
    }
}
