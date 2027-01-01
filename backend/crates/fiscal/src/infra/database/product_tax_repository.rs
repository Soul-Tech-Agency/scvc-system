use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::corrupt;
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::enterprise::entities::product_tax::ProductTax;
use crate::enterprise::value_objects::commercial_unit::CommercialUnit;
use crate::enterprise::value_objects::ncm::Ncm;

#[derive(sqlx::FromRow)]
struct ProductTaxRow {
    company_id: Uuid,
    product_id: Uuid,
    ncm: String,
    unit: String,
}

impl ProductTaxRow {
    fn into_tax(self) -> Result<ProductTax, RepositoryError> {
        Ok(ProductTax::new(
            self.company_id,
            self.product_id,
            Ncm::new(&self.ncm).map_err(corrupt)?,
            Some(CommercialUnit::new(&self.unit).map_err(corrupt)?),
        ))
    }
}

pub struct PgProductTaxRepository {
    pool: PgPool,
}

impl PgProductTaxRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ProductTaxRepository for PgProductTaxRepository {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ProductTax>, RepositoryError> {
        sqlx::query_as::<_, ProductTaxRow>(
            "SELECT company_id, product_id, ncm, unit FROM fiscal.product_taxes
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(company_id)
        .bind(product_id)
        .fetch_optional(&self.pool)
        .await?
        .map(ProductTaxRow::into_tax)
        .transpose()
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<ProductTax>, RepositoryError> {
        let items = sqlx::query_as::<_, ProductTaxRow>(
            "SELECT company_id, product_id, ncm, unit FROM fiscal.product_taxes
             WHERE company_id = $1
             ORDER BY product_id LIMIT $2 OFFSET $3",
        )
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ProductTaxRow::into_tax)
        .collect::<Result<_, _>>()?;
        let total: i64 =
            sqlx::query_scalar("SELECT count(*) FROM fiscal.product_taxes WHERE company_id = $1")
                .bind(company_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(Page { items, total })
    }

    async fn products_with_ncms(
        &self,
        company_id: Uuid,
        ncms: &[Ncm],
    ) -> Result<Vec<(Uuid, Ncm)>, RepositoryError> {
        let ncms: Vec<&str> = ncms.iter().map(Ncm::as_str).collect();
        sqlx::query_as::<_, (Uuid, String)>(
            "SELECT product_id, ncm FROM fiscal.product_taxes
             WHERE company_id = $1 AND ncm = ANY($2)
             ORDER BY product_id",
        )
        .bind(company_id)
        .bind(ncms)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|(id, ncm)| Ok((id, Ncm::new(&ncm).map_err(corrupt)?)))
        .collect()
    }

    async fn save(
        &self,
        tax: &ProductTax,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO fiscal.product_taxes (company_id, product_id, ncm, unit)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (company_id, product_id) DO UPDATE SET ncm = EXCLUDED.ncm, unit = EXCLUDED.unit",
        )
        .bind(tax.company_id())
        .bind(tax.product_id())
        .bind(tax.ncm().as_str())
        .bind(tax.unit().as_str())
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::product_tax;
    use crate::infra::database::testing::{action, migrate};

    #[sqlx::test(migrations = false)]
    async fn creates_changes_and_lists_the_fiscal_data_of_the_company(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductTaxRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let mut corn = product_tax(company_id, Uuid::now_v7());
        repository
            .save(&corn, &action(corn.product_id()))
            .await
            .unwrap();
        corn.change(None, Some(CommercialUnit::new("SC").unwrap()));
        repository
            .save(&corn, &action(corn.product_id()))
            .await
            .unwrap();
        let other = product_tax(Uuid::now_v7(), Uuid::now_v7());
        repository
            .save(&other, &action(other.product_id()))
            .await
            .unwrap();

        let found = repository
            .find(company_id, corn.product_id())
            .await
            .unwrap()
            .unwrap();
        let page = repository
            .list(company_id, &PageRequest::new(None, None).unwrap())
            .await
            .unwrap();

        assert_eq!(found, corn);
        assert_eq!(page.total, 1);
        assert_eq!(page.items, [corn]);
    }

    #[sqlx::test(migrations = false)]
    async fn finds_the_products_of_the_company_with_any_of_the_ncms(pool: PgPool) {
        migrate(&pool).await;
        let repository = PgProductTaxRepository::new(pool.clone());
        let company_id = Uuid::now_v7();
        let corn = product_tax(company_id, Uuid::now_v7());
        let mut soy = product_tax(company_id, Uuid::now_v7());
        soy.change(Some(Ncm::new("12019000").unwrap()), None);
        let other = product_tax(Uuid::now_v7(), Uuid::now_v7());
        for tax in [&corn, &soy, &other] {
            repository
                .save(tax, &action(tax.product_id()))
                .await
                .unwrap();
        }

        for (ncms, found) in [
            (vec!["10059010"], vec![&corn]),
            (vec!["12019000", "10059010"], vec![&corn, &soy]),
            (vec!["10019900"], vec![]),
            (vec![], vec![]),
        ] {
            let asked: Vec<Ncm> = ncms.iter().map(|ncm| Ncm::new(ncm).unwrap()).collect();
            let mut products = repository
                .products_with_ncms(company_id, &asked)
                .await
                .unwrap();
            let mut expected: Vec<(Uuid, Ncm)> = found
                .into_iter()
                .map(|tax| (tax.product_id(), tax.ncm().clone()))
                .collect();
            products.sort_by_key(|(id, _)| *id);
            expected.sort_by_key(|(id, _)| *id);

            assert_eq!(products, expected, "{ncms:?}");
        }
    }
}
