use async_trait::async_trait;
use data_export::{CompanyDataSource, ExportBatch, FIRST_PAGE};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct InventoryCompanyData {
    pool: PgPool,
}

impl InventoryCompanyData {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyDataSource for InventoryCompanyData {
    fn folder(&self) -> &'static str {
        "estoque"
    }

    async fn files(&self, company_id: Uuid, page: u32) -> Result<ExportBatch, UseCaseError> {
        if page != FIRST_PAGE {
            return Ok(ExportBatch::last(Vec::new()));
        }
        Ok(ExportBatch::last(
            inventory::export_company(&self.pool, company_id).await?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::testing::{paths_of, product_of, text_of};

    #[sqlx::test]
    async fn hands_the_stock_files_at_once_in_its_folder(pool: PgPool) {
        inventory::migrate(&pool).await.unwrap();
        let source = InventoryCompanyData::new(pool);

        let batch = source.files(Uuid::now_v7(), FIRST_PAGE).await.unwrap();

        assert_eq!(source.folder(), "estoque");
        assert!(!batch.has_more);
        assert!(!batch.entries.is_empty());
        assert!(
            paths_of(&batch)
                .iter()
                .all(|path| path.starts_with("estoque/"))
        );
    }

    #[sqlx::test]
    async fn hands_only_the_products_of_the_company_asked_for_and_nothing_on_a_later_page(
        pool: PgPool,
    ) {
        inventory::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let own = product_of(
            &pool,
            company_id,
            "Soja Nossa",
            "grain",
            Some("soybean"),
            "kilogram",
        )
        .await;
        let foreign = product_of(
            &pool,
            Uuid::now_v7(),
            "Milho Alheio",
            "grain",
            Some("corn"),
            "kilogram",
        )
        .await;
        let source = InventoryCompanyData::new(pool);

        let first = source.files(company_id, FIRST_PAGE).await.unwrap();
        let second = source.files(company_id, FIRST_PAGE + 1).await.unwrap();

        let products = text_of(&first, "estoque/produtos.csv");
        assert!(products.contains(&own.to_string()) && products.contains("Soja Nossa"));
        assert!(!products.contains(&foreign.to_string()) && !products.contains("Milho Alheio"));
        assert!(second.entries.is_empty() && !second.has_more);
    }
}
