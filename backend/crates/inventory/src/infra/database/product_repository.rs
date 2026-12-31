use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::residue_setting_repository::clear_residue_marks;
use super::{corrupt, write_error};
use crate::application::repositories::traits::product_repository::{
    ProductFilter, ProductRepository,
};
use crate::enterprise::entities::product::{Product, ProductRecord};
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

macro_rules! select_products {
    () => {
        "SELECT id, company_id, name, category, subcategory, unit, package_grams, created_at,
                deleted_at
         FROM inventory.products"
    };
}

macro_rules! filter_products {
    () => {
        " WHERE company_id = $1 AND deleted_at IS NULL
            AND ($2::text IS NULL OR category = $2)
            AND ($3::text IS NULL OR subcategory = $3)
            AND ($4::text IS NULL OR normalized_name LIKE '%' || $4 || '%')"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct ProductRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    category: String,
    subcategory: Option<String>,
    unit: String,
    package_grams: Option<i64>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl ProductRow {
    pub(super) fn into_product(self) -> Result<Product, RepositoryError> {
        Product::restore(ProductRecord {
            id: self.id,
            company_id: self.company_id,
            name: self.name,
            category: ProductCategory::new(&self.category, self.subcategory.as_deref())
                .map_err(corrupt)?,
            unit: self.unit.parse::<MeasurementUnit>().map_err(corrupt)?,
            package_grams: self.package_grams,
            created_at: self.created_at,
            deleted_at: self.deleted_at,
        })
        .map_err(corrupt)
    }
}

pub struct PgProductRepository {
    pool: PgPool,
}

impl PgProductRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ProductRepository for PgProductRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        sqlx::query_as::<_, ProductRow>(concat!(
            select_products!(),
            " WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductRow::into_product)
        .transpose()
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        sqlx::query_as::<_, ProductRow>(concat!(
            select_products!(),
            " WHERE company_id = $1 AND id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductRow::into_product)
        .transpose()
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Product>, RepositoryError> {
        sqlx::query_as::<_, ProductRow>(concat!(
            select_products!(),
            " WHERE company_id = $1 AND id = ANY($2)"
        ))
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductRow::into_product)
        .collect()
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductFilter,
        page: &PageRequest,
    ) -> Result<Page<Product>, RepositoryError> {
        let search = filter.search.as_ref().map(|search| search.as_str());
        let items = sqlx::query_as::<_, ProductRow>(concat!(
            select_products!(),
            filter_products!(),
            " ORDER BY created_at DESC, id DESC LIMIT $5 OFFSET $6"
        ))
        .bind(company_id)
        .bind(filter.category.as_deref())
        .bind(filter.subcategory.as_deref())
        .bind(search)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductRow::into_product)
        .collect::<Result<_, _>>()?;

        let total: i64 = sqlx::query_scalar(concat!(
            "SELECT count(*) FROM inventory.products",
            filter_products!()
        ))
        .bind(company_id)
        .bind(filter.category.as_deref())
        .bind(filter.subcategory.as_deref())
        .bind(search)
        .fetch_one(&self.pool)
        .await?;

        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.products
               WHERE company_id = $1 AND name = $2 AND deleted_at IS NULL
                 AND ($3::uuid IS NULL OR id <> $3))",
        )
        .bind(company_id)
        .bind(name)
        .bind(except)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn has_stock(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.stock_balances
               WHERE company_id = $1 AND product_id = $2 AND quantity <> 0)",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE product_id = $1)",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn residue_of(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT name FROM inventory.products
             WHERE company_id = $1 AND residue_product_id = $2 AND deleted_at IS NULL
             ORDER BY name, id
             LIMIT 1",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn is_residue_product(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.products
               WHERE company_id = $1
                 AND (residue_product_id = $2 OR (id = $2 AND is_residue)))",
        )
        .bind(company_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn register(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO inventory.products
               (id, company_id, name, normalized_name, category, subcategory, unit, package_grams,
                created_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(product.id())
        .bind(product.company_id())
        .bind(product.name())
        .bind(product.normalized_name().as_str())
        .bind(product.category().category())
        .bind(product.category().subcategory())
        .bind(product.unit().as_str())
        .bind(product.package_grams())
        .bind(product.created_at())
        .bind(product.deleted_at())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn save(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let seen: Option<Uuid> = sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT residue_product_id FROM inventory.products
             WHERE id = $1 AND company_id = $2",
        )
        .bind(product.id())
        .bind(product.company_id())
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        let mut ids: Vec<Uuid> = std::iter::once(product.id()).chain(seen).collect();
        ids.sort();
        let locked: Vec<(Uuid, Option<DateTime<Utc>>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, deleted_at, residue_product_id FROM inventory.products
             WHERE company_id = $1 AND id = ANY($2)
             ORDER BY id
             FOR UPDATE",
        )
        .bind(product.company_id())
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(write_error)?;
        let mut action = action.clone();
        let Some((stored, residue_product_id)) = locked
            .iter()
            .find(|(id, _, _)| *id == product.id())
            .map(|(_, deleted_at, residue)| (*deleted_at, *residue))
        else {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        };
        if residue_product_id != seen {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        if stored.is_none() && product.deleted_at().is_some() {
            let has_stock: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                   SELECT 1 FROM inventory.stock_balances
                   WHERE company_id = $1 AND product_id = $2 AND quantity <> 0)",
            )
            .bind(product.company_id())
            .bind(product.id())
            .fetch_one(&mut *tx)
            .await?;
            if has_stock {
                return Err(RepositoryError::Conflict(
                    "inventory.stock_balances".to_string(),
                ));
            }
            let is_residue: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                   SELECT 1 FROM inventory.products
                   WHERE company_id = $1 AND residue_product_id = $2 AND deleted_at IS NULL)",
            )
            .bind(product.company_id())
            .bind(product.id())
            .fetch_one(&mut *tx)
            .await?;
            if is_residue {
                return Err(RepositoryError::Conflict(
                    "products_residue_product_fkey".to_string(),
                ));
            }
            if let Some(residue_id) = residue_product_id {
                sqlx::query(
                    "UPDATE inventory.products SET residue_product_id = NULL
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(product.id())
                .bind(product.company_id())
                .execute(&mut *tx)
                .await?;
                clear_residue_marks(&mut tx, product.company_id(), &[residue_id]).await?;
                for (state, value) in [
                    (&mut action.before, serde_json::json!(residue_id)),
                    (&mut action.after, serde_json::Value::Null),
                ] {
                    if let Some(serde_json::Value::Object(fields)) = state {
                        fields.insert("residue_product_id".to_string(), value);
                    }
                }
            }
        }
        let updated = sqlx::query(
            "UPDATE inventory.products
             SET name = $3, normalized_name = $4, package_grams = $5, deleted_at = $6
             WHERE id = $1 AND company_id = $2",
        )
        .bind(product.id())
        .bind(product.company_id())
        .bind(product.name())
        .bind(product.normalized_name().as_str())
        .bind(product.package_grams())
        .bind(product.deleted_at())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        outbox::enqueue(&mut tx, &action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let locked: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory.products
             WHERE id = $1 AND company_id = $2
             FOR UPDATE",
        )
        .bind(product.id())
        .bind(product.company_id())
        .fetch_optional(&mut *tx)
        .await?;
        if locked.is_none() {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM inventory.movement_lines WHERE product_id = $1)",
        )
        .bind(product.id())
        .fetch_one(&mut *tx)
        .await?;
        if in_use {
            return Err(RepositoryError::Conflict(
                "inventory.movement_lines".to_string(),
            ));
        }
        let is_residue: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM inventory.products
               WHERE company_id = $1
                 AND (residue_product_id = $2 OR (id = $2 AND is_residue)))",
        )
        .bind(product.company_id())
        .bind(product.id())
        .fetch_one(&mut *tx)
        .await?;
        if is_residue {
            return Err(RepositoryError::Conflict(
                "products_residue_product_fkey".to_string(),
            ));
        }
        let deleted = sqlx::query(
            "DELETE FROM inventory.products
             WHERE id = $1 AND company_id = $2",
        )
        .bind(product.id())
        .bind(product.company_id())
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        outbox::enqueue(&mut tx, action, events).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{diesel, seed};
    use crate::enterprise::value_objects::product::normalized_name::NormalizedName;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn unit_for(category: &ProductCategory) -> MeasurementUnit {
        [
            MeasurementUnit::Kilogram,
            MeasurementUnit::Liter,
            MeasurementUnit::Unit,
        ]
        .into_iter()
        .find(|unit| category.allows(*unit))
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_category_check_takes_every_pair_of_the_code(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let company_id = Uuid::now_v7();

        for (index, category) in ProductCategory::all().into_iter().enumerate() {
            let product = Product::new(
                company_id,
                &format!("Produto {index}"),
                category,
                unit_for(&category),
            )
            .unwrap();
            repository
                .register(&product, &action(product.id()))
                .await
                .unwrap();
            assert_eq!(
                repository
                    .find_by_id(company_id, product.id())
                    .await
                    .unwrap(),
                Some(product)
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_category_check_refuses_a_grain_without_crop_and_a_sub_item_of_another_category(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let insert = |category: &'static str, subcategory: Option<&'static str>| {
            sqlx::query(
                "INSERT INTO inventory.products
                   (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
                 VALUES ($1, $2, 'x', 'x', $3, $4, 'kilogram', now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(category)
            .bind(subcategory)
            .execute(&pool)
        };

        assert!(insert("grain", None).await.is_err());
        assert!(insert("grain", Some("urea")).await.is_err());
        assert!(insert("other", Some("other")).await.is_err());
        assert!(insert("other", None).await.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn the_weight_of_a_package_is_saved_changed_and_empty_in_a_seed_of_before(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let stored = async |id: Uuid| {
            repository
                .find_by_id(company_id, id)
                .await
                .unwrap()
                .unwrap()
                .package_grams()
        };
        let mut product = seed(company_id);
        product.set_package_grams(Some(20_500)).unwrap();
        repository
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        let before = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.products
               (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
             VALUES ($1, $2, 'Semente Antiga', 'semente antiga', 'seed', 'corn', 'kilogram',
                     now())",
        )
        .bind(before)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(stored(product.id()).await, Some(20_500));
        assert_eq!(stored(before).await, None);

        product.set_package_grams(None).unwrap();
        repository
            .save(&product, &action(product.id()))
            .await
            .unwrap();
        assert_eq!(stored(product.id()).await, None);
    }

    #[sqlx::test(migrations = false)]
    async fn the_name_is_unique_among_products_not_removed(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut first = diesel(company_id);
        repository
            .register(&first, &action(first.id()))
            .await
            .unwrap();

        let twin = diesel(company_id);
        assert!(matches!(
            repository.register(&twin, &action(twin.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            repository
                .name_taken(company_id, "Diesel S10", None)
                .await
                .unwrap()
        );
        assert!(
            !repository
                .name_taken(company_id, "Diesel S10", Some(first.id()))
                .await
                .unwrap()
        );

        first.remove();
        repository.save(&first, &action(first.id())).await.unwrap();
        repository
            .register(&twin, &action(twin.id()))
            .await
            .unwrap();
        assert!(
            repository
                .find_by_id(company_id, first.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            repository
                .find_any(company_id, first.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn lists_by_category_and_searches_the_name_without_accents(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let oil = Product::new(
            company_id,
            "Óleo de motor 15W40",
            ProductCategory::new("lubricant", Some("engine_oil")).unwrap(),
            MeasurementUnit::Liter,
        )
        .unwrap();
        let diesel = diesel(company_id);
        for product in [&oil, &diesel] {
            repository
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let page = PageRequest::new(None, None).unwrap();
        let names = |page: Page<Product>| {
            page.items
                .iter()
                .map(|product| product.name().to_string())
                .collect::<Vec<_>>()
        };

        let searched = repository
            .list(
                company_id,
                &ProductFilter {
                    search: Some(NormalizedName::new("OLEO")),
                    ..ProductFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let fuel = repository
            .list(
                company_id,
                &ProductFilter {
                    category: Some("fuel".to_string()),
                    subcategory: Some("diesel_s10".to_string()),
                    ..ProductFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let all = repository
            .list(company_id, &ProductFilter::default(), &page)
            .await
            .unwrap();

        assert_eq!(names(searched), ["Óleo de motor 15W40"]);
        assert_eq!(names(fuel), ["Diesel S10"]);
        assert_eq!(all.total, 2);
        assert_eq!(names(all), ["Diesel S10", "Óleo de motor 15W40"]);
    }

    #[sqlx::test(migrations = false)]
    async fn purge_deletes_a_product_in_no_line_and_publishes_its_events(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let product = diesel(Uuid::now_v7());
        repository
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        let event = EventEnvelope::new(
            &shared_kernel::Caller::system(None),
            &shared_kernel::events::ProductPurged {
                product_id: product.id(),
                company_id: product.company_id(),
            },
        );

        repository
            .purge(&product, &action(product.id()), &[event])
            .await
            .unwrap();

        assert!(
            repository
                .find_any(product.company_id(), product.id())
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            outbox_types(&pool)
                .await
                .contains(&"ProductPurged".to_string())
        );
        assert!(
            !repository
                .in_use(product.company_id(), product.id())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn products_with_the_same_name_registered_at_once_leave_one(pool: PgPool) {
        migrate(&pool).await;
        let repository = std::sync::Arc::new(PgProductRepository::new(pool.clone()));
        let company_id = Uuid::now_v7();

        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let repository = repository.clone();
                let rival = diesel(company_id);
                tokio::spawn(async move { repository.register(&rival, &action(rival.id())).await })
            })
            .collect();
        let mut registered = 0;
        for task in tasks {
            match task.await.unwrap() {
                Ok(()) => registered += 1,
                Err(RepositoryError::Conflict(_)) => {}
                other => panic!("expected a conflict, got {other:?}"),
            }
        }

        assert_eq!(registered, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn removing_a_product_that_holds_stock_is_a_conflict_and_writes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let mut product = diesel(Uuid::now_v7());
        repository
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, quantity, value)
             VALUES ($1, $2, 10, 5)",
        )
        .bind(product.company_id())
        .bind(product.id())
        .execute(&pool)
        .await
        .unwrap();
        let before = outbox_types(&pool).await.len();
        product.remove();

        assert!(matches!(
            repository.save(&product, &action(product.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            repository
                .find_by_id(product.company_id(), product.id())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(outbox_types(&pool).await.len(), before);
    }

    #[sqlx::test(migrations = false)]
    async fn a_rename_or_a_removal_over_zero_balances_ignores_the_stock_check(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let mut product = diesel(Uuid::now_v7());
        repository
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, quantity, value)
             VALUES ($1, $2, 0, 0)",
        )
        .bind(product.company_id())
        .bind(product.id())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, quantity, value)
             VALUES ($1, $2, $3, 0, 0)",
        )
        .bind(product.company_id())
        .bind(product.id())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        product.rename("Diesel S10 Aditivado").unwrap();
        repository
            .save(&product, &action(product.id()))
            .await
            .unwrap();
        product.remove();
        repository
            .save(&product, &action(product.id()))
            .await
            .unwrap();
        repository
            .save(&product, &action(product.id()))
            .await
            .unwrap();

        let stored = repository
            .find_any(product.company_id(), product.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.name(), "Diesel S10 Aditivado");
        assert!(stored.is_removed());
    }

    #[sqlx::test(migrations = false)]
    async fn saving_a_product_that_is_gone_or_of_another_company_is_a_conflict(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductRepository::new(pool.clone());
        let product = diesel(Uuid::now_v7());
        repository
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        let before = outbox_types(&pool).await.len();
        let never_stored = diesel(Uuid::now_v7());
        let mut elsewhere = Product::restore(ProductRecord {
            id: product.id(),
            company_id: Uuid::now_v7(),
            name: product.name().to_string(),
            category: *product.category(),
            unit: product.unit(),
            package_grams: None,
            created_at: product.created_at(),
            deleted_at: None,
        })
        .unwrap();
        elsewhere.remove();

        assert!(matches!(
            repository
                .save(&never_stored, &action(never_stored.id()))
                .await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(matches!(
            repository.save(&elsewhere, &action(elsewhere.id())).await,
            Err(RepositoryError::Conflict(_))
        ));
        assert!(
            repository
                .find_by_id(product.company_id(), product.id())
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(outbox_types(&pool).await.len(), before);
    }
}
