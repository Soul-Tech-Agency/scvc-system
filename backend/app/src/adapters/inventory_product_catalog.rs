use async_trait::async_trait;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const KILOGRAM: &str = "kilogram";
const SEARCH_LIMIT: u32 = 200;

pub struct InventoryProductCatalog {
    pool: PgPool,
}

impl InventoryProductCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl weighing::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<weighing::CatalogProduct>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|product| weighing::CatalogProduct {
                id: product.id,
                name: product.name,
                measured_in_kilograms: product.unit == KILOGRAM,
                category: product.category,
                subcategory: product.subcategory,
                unit: product.unit,
            })
            .collect())
    }

    async fn search_ids(
        &self,
        company_id: Uuid,
        term: &str,
        limit: u32,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            inventory::search_product_ids(&self.pool, company_id, term, limit.min(SEARCH_LIMIT))
                .await?,
        )
    }
}

fn finance_product(product: inventory::ProductSummary) -> finance::ProductInfo {
    finance::ProductInfo {
        id: product.id,
        name: product.name,
        category: product.category,
        subcategory: product.subcategory,
        unit: product.unit,
        package_grams: product.package_grams,
    }
}

#[async_trait]
impl finance::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::ProductInfo>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(finance_product)
            .collect())
    }

    async fn find_even_removed(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::RecordedProductInfo>, UseCaseError> {
        Ok(
            inventory::find_recorded_products(&self.pool, company_id, ids)
                .await?
                .into_iter()
                .map(|recorded| finance::RecordedProductInfo {
                    product: finance_product(recorded.product),
                    removed: recorded.removed,
                })
                .collect(),
        )
    }

    async fn grains_of_crop(
        &self,
        company_id: Uuid,
        crop: &str,
    ) -> Result<Vec<finance::ProductInfo>, UseCaseError> {
        let mut conn = self.pool.acquire().await.map_err(RepositoryError::from)?;
        Ok(inventory::find_grain_products(&mut conn, company_id)
            .await?
            .into_iter()
            .filter(|product| product.subcategory.as_deref() == Some(crop))
            .map(finance_product)
            .collect())
    }
}

#[async_trait]
impl fiscal::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<fiscal::ProductInfo>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|product| fiscal::ProductInfo {
                id: product.id,
                name: product.name,
                category: product.category,
                subcategory: product.subcategory,
                unit: product.unit,
            })
            .collect())
    }
}

#[async_trait]
impl drying::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<drying::CatalogProduct>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|product| drying::CatalogProduct {
                id: product.id,
                name: product.name,
                category: product.category,
            })
            .collect())
    }
}

#[async_trait]
impl procurement::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<procurement::ProductInfo>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|product| procurement::ProductInfo {
                id: product.id,
                name: product.name,
                category: product.category,
            })
            .collect())
    }
}

#[async_trait]
impl farming::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<farming::CatalogProduct>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(|product| farming::CatalogProduct {
                id: product.id,
                name: product.name,
                category: product.category,
                subcategory: product.subcategory,
                unit: product.unit,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::product_of;

    #[sqlx::test]
    async fn weighing_searches_the_company_s_products_by_name(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soybean = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        product_of(&pool, company_id, "Diesel", "other", None, "liter").await;
        let catalog = InventoryProductCatalog::new(pool);

        let found = weighing::ProductCatalog::search_ids(&catalog, company_id, "soja", 200)
            .await
            .unwrap();
        let elsewhere = weighing::ProductCatalog::search_ids(&catalog, Uuid::now_v7(), "soja", 200)
            .await
            .unwrap();

        assert_eq!(found, [soybean]);
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test]
    async fn farming_gets_only_the_companys_products(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let disperse = product_of(
            &pool,
            company_id,
            "Diesel S10",
            "fuel",
            Some("diesel_s10"),
            "liter",
        )
        .await;
        let elsewhere = product_of(
            &pool,
            Uuid::now_v7(),
            "Diesel S10",
            "fuel",
            Some("diesel_s10"),
            "liter",
        )
        .await;
        let catalog = InventoryProductCatalog::new(pool);

        let products = farming::ProductCatalog::find(&catalog, company_id, &[disperse, elsewhere])
            .await
            .unwrap();

        assert_eq!(
            products,
            [farming::CatalogProduct {
                id: disperse,
                name: "Diesel S10".to_string(),
                category: "fuel".to_string(),
                subcategory: Some("diesel_s10".to_string()),
                unit: "liter".to_string(),
            }]
        );
    }

    #[sqlx::test]
    async fn weighing_gets_the_products_with_whether_they_are_measured_in_kilograms(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let diesel = product_of(
            &pool,
            company_id,
            "Diesel S10",
            "fuel",
            Some("diesel_s10"),
            "liter",
        )
        .await;
        let catalog = InventoryProductCatalog::new(pool);

        let mut products =
            weighing::ProductCatalog::find(&catalog, company_id, &[soy, diesel, Uuid::now_v7()])
                .await
                .unwrap();
        products.sort_by(|a, b| a.name.cmp(&b.name));

        assert_eq!(
            products,
            [
                weighing::CatalogProduct {
                    id: diesel,
                    name: "Diesel S10".to_string(),
                    measured_in_kilograms: false,
                    category: "fuel".to_string(),
                    subcategory: Some("diesel_s10".to_string()),
                    unit: "liter".to_string(),
                },
                weighing::CatalogProduct {
                    id: soy,
                    name: "Soja".to_string(),
                    measured_in_kilograms: true,
                    category: "grain".to_string(),
                    subcategory: Some("soybean".to_string()),
                    unit: "kilogram".to_string(),
                },
            ]
        );
    }

    #[sqlx::test]
    async fn finance_and_fiscal_get_the_products_of_the_company_only(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let other = product_of(
            &pool,
            Uuid::now_v7(),
            "Milho",
            "grain",
            Some("corn"),
            "kilogram",
        )
        .await;
        sqlx::query("UPDATE inventory.products SET package_grams = 20000 WHERE id = $1")
            .bind(soy)
            .execute(&pool)
            .await
            .unwrap();
        let catalog = InventoryProductCatalog::new(pool);

        let finance = finance::ProductCatalog::find(&catalog, company_id, &[soy, other])
            .await
            .unwrap();
        sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE id = $1")
            .bind(soy)
            .execute(&catalog.pool)
            .await
            .unwrap();
        let recorded =
            finance::ProductCatalog::find_even_removed(&catalog, company_id, &[soy, other])
                .await
                .unwrap();
        let removed = finance::ProductCatalog::find(&catalog, company_id, &[soy])
            .await
            .unwrap();
        sqlx::query("UPDATE inventory.products SET deleted_at = NULL WHERE id = $1")
            .bind(soy)
            .execute(&catalog.pool)
            .await
            .unwrap();
        let fiscal = fiscal::ProductCatalog::find(&catalog, company_id, &[soy, other])
            .await
            .unwrap();

        assert_eq!(
            recorded,
            [finance::RecordedProductInfo {
                product: finance[0].clone(),
                removed: true,
            }]
        );
        assert!(removed.is_empty());
        assert_eq!(
            finance,
            [finance::ProductInfo {
                id: soy,
                name: "Soja".to_string(),
                category: "grain".to_string(),
                subcategory: Some("soybean".to_string()),
                unit: "kilogram".to_string(),
                package_grams: Some(20_000),
            }]
        );
        assert_eq!(
            fiscal,
            [fiscal::ProductInfo {
                id: soy,
                name: "Soja".to_string(),
                category: "grain".to_string(),
                subcategory: Some("soybean".to_string()),
                unit: "kilogram".to_string(),
            }]
        );
    }

    #[sqlx::test]
    async fn finance_gets_the_grains_of_a_crop_of_the_company_only(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let kilogram = "kilogram";
        let soy = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            kilogram,
        )
        .await;
        product_of(&pool, company_id, "Milho", "grain", Some("corn"), kilogram).await;
        product_of(&pool, company_id, "Diesel", "other", None, "liter").await;
        product_of(
            &pool,
            Uuid::now_v7(),
            "Soja",
            "grain",
            Some("soybean"),
            kilogram,
        )
        .await;
        let catalog = InventoryProductCatalog::new(pool);

        let found = finance::ProductCatalog::grains_of_crop(&catalog, company_id, "soybean")
            .await
            .unwrap();

        let ids: Vec<Uuid> = found.iter().map(|product| product.id).collect();
        assert_eq!(ids, [soy]);
    }

    #[sqlx::test]
    async fn drying_and_procurement_get_the_products_of_the_company_only(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let soy = product_of(
            &pool,
            company_id,
            "Soja",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let other = product_of(
            &pool,
            Uuid::now_v7(),
            "Milho",
            "grain",
            Some("corn"),
            "kilogram",
        )
        .await;
        let catalog = InventoryProductCatalog::new(pool);

        assert_eq!(
            drying::ProductCatalog::find(&catalog, company_id, &[soy, other])
                .await
                .unwrap(),
            [drying::CatalogProduct {
                id: soy,
                name: "Soja".to_string(),
                category: "grain".to_string(),
            }]
        );
        assert_eq!(
            procurement::ProductCatalog::find(&catalog, company_id, &[soy, other])
                .await
                .unwrap(),
            [procurement::ProductInfo {
                id: soy,
                name: "Soja".to_string(),
                category: "grain".to_string(),
            }]
        );
    }
}
