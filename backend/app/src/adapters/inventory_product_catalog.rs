use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

const KILOGRAM: &str = "kilogram";

pub struct InventoryProductCatalog {
    pool: PgPool,
}

impl InventoryProductCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn to_weighing(product: inventory::ProductSummary) -> weighing::CatalogProduct {
    weighing::CatalogProduct {
        id: product.id,
        measured_in_kilograms: product.unit == KILOGRAM,
        name: product.name,
    }
}

fn to_finance(product: inventory::ProductSummary) -> finance::CatalogProduct {
    finance::CatalogProduct {
        id: product.id,
        name: product.name,
        category: product.category,
        subcategory: product.subcategory,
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
            .map(to_weighing)
            .collect())
    }
}

#[async_trait]
impl finance::ProductCatalog for InventoryProductCatalog {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::CatalogProduct>, UseCaseError> {
        Ok(inventory::find_products(&self.pool, company_id, ids)
            .await?
            .into_iter()
            .map(to_finance)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(unit: &str) -> inventory::ProductSummary {
        inventory::ProductSummary {
            id: Uuid::now_v7(),
            name: "Soja".into(),
            category: "grain".into(),
            subcategory: Some("soybean".into()),
            unit: unit.into(),
        }
    }

    #[test]
    fn only_a_kilogram_product_is_measured_in_kilograms() {
        assert!(to_weighing(product("kilogram")).measured_in_kilograms);
        assert!(!to_weighing(product("liter")).measured_in_kilograms);
        assert!(!to_weighing(product("unit")).measured_in_kilograms);
    }

    #[test]
    fn finance_gets_the_category_and_subcategory() {
        let source = product("kilogram");
        let id = source.id;

        let mapped = to_finance(source);

        assert_eq!(
            mapped,
            finance::CatalogProduct {
                id,
                name: "Soja".into(),
                category: "grain".into(),
                subcategory: Some("soybean".into()),
            }
        );
    }
}
