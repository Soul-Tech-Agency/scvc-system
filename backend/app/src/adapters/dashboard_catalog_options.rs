use async_trait::async_trait;
use dashboard::{
    AccountOption, CategoryKind, CategoryOption, Harvest, ProductMeasure, ProductOption,
};
use inventory::{HarvestSummary, ProductSummary};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

const GRAIN: &str = "grain";

pub struct DashboardCatalogOptions {
    pool: PgPool,
}

impl DashboardCatalogOptions {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn connection(
        &self,
    ) -> Result<sqlx::pool::PoolConnection<sqlx::Postgres>, RepositoryError> {
        Ok(self.pool.acquire().await?)
    }
}

pub(super) fn crop(product: &ProductSummary) -> Option<String> {
    (product.category == GRAIN)
        .then(|| product.subcategory.clone())
        .flatten()
}

pub(super) fn measure(product: &ProductSummary) -> Result<ProductMeasure, UseCaseError> {
    match product.unit.as_str() {
        "kilogram" => Ok(ProductMeasure::Kilogram),
        "liter" => Ok(ProductMeasure::Liter),
        "unit" => Ok(ProductMeasure::Unit),
        unit => Err(
            RepositoryError::Unexpected(format!("unknown measurement unit {unit}").into()).into(),
        ),
    }
}

pub(super) fn harvest(summary: HarvestSummary) -> Harvest {
    Harvest {
        id: summary.id,
        name: summary.name,
        crop: summary.crop,
        season: summary.season,
        starts_on: summary.starts_on,
        ends_on: summary.ends_on,
    }
}

fn unit_label(product: &ProductSummary) -> Result<&'static str, UseCaseError> {
    if product.category == GRAIN {
        return Ok("sc");
    }
    Ok(match measure(product)? {
        ProductMeasure::Kilogram => "kg",
        ProductMeasure::Liter => "L",
        ProductMeasure::Unit => "un",
    })
}

#[async_trait]
impl dashboard::CatalogOptions for DashboardCatalogOptions {
    async fn accounts(&self, company_id: Uuid) -> Result<Vec<AccountOption>, UseCaseError> {
        Ok(finance::find_account_names(&self.pool, company_id)
            .await?
            .into_iter()
            .map(|account| AccountOption {
                id: account.id,
                name: account.name,
            })
            .collect())
    }

    async fn categories(&self, company_id: Uuid) -> Result<Vec<CategoryOption>, UseCaseError> {
        Ok(finance::find_category_names(&self.pool, company_id)
            .await?
            .into_iter()
            .map(|category| CategoryOption {
                id: category.id,
                name: category.name,
                kind: match category.kind {
                    finance::CategoryKind::Income => CategoryKind::Income,
                    finance::CategoryKind::Expense => CategoryKind::Expense,
                },
                is_payroll: category.is_payroll,
            })
            .collect())
    }

    async fn products(&self, company_id: Uuid) -> Result<Vec<ProductOption>, UseCaseError> {
        let mut connection = self.connection().await?;
        inventory::find_company_products(&mut connection, company_id)
            .await?
            .into_iter()
            .map(|product| {
                Ok(ProductOption {
                    unit_label: unit_label(&product)?.to_string(),
                    crop: crop(&product),
                    id: product.id,
                    name: product.name,
                })
            })
            .collect()
    }

    async fn harvests(&self, company_id: Uuid) -> Result<Vec<Harvest>, UseCaseError> {
        let mut connection = self.connection().await?;
        Ok(
            inventory::find_harvests_by_crop(&mut connection, company_id)
                .await?
                .into_iter()
                .map(harvest)
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(category: &str, subcategory: Option<&str>, unit: &str) -> ProductSummary {
        ProductSummary {
            id: Uuid::now_v7(),
            name: "Produto".to_string(),
            category: category.to_string(),
            subcategory: subcategory.map(str::to_string),
            unit: unit.to_string(),
            package_grams: None,
        }
    }

    #[test]
    fn only_a_grain_has_a_crop_and_a_seed_of_the_same_crop_has_none() {
        assert_eq!(
            crop(&summary("grain", Some("soybean"), "kilogram")).as_deref(),
            Some("soybean")
        );
        assert_eq!(crop(&summary("seed", Some("soybean"), "kilogram")), None);
        assert_eq!(crop(&summary("fuel", None, "liter")), None);
    }

    #[test]
    fn a_grain_is_labeled_in_sacks_and_any_other_product_in_its_own_unit() {
        for (product, label) in [
            (summary("grain", Some("corn"), "kilogram"), "sc"),
            (summary("seed", Some("corn"), "kilogram"), "kg"),
            (summary("fuel", None, "liter"), "L"),
            (summary("part", None, "unit"), "un"),
        ] {
            assert_eq!(unit_label(&product).unwrap(), label);
        }
        assert!(unit_label(&summary("fuel", None, "gallon")).is_err());
    }
}
