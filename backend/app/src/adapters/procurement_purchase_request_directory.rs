use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct ProcurementPurchaseRequestDirectory {
    pool: PgPool,
}

impl ProcurementPurchaseRequestDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl finance::PurchaseRequestDirectory for ProcurementPurchaseRequestDirectory {
    async fn find(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<finance::PurchaseRequestInfo>, UseCaseError> {
        Ok(
            procurement::find_purchase_requests(&self.pool, company_id, ids)
                .await?
                .into_iter()
                .map(|request| finance::PurchaseRequestInfo {
                    id: request.id,
                    number: request.number,
                    status: request.status,
                    item: request.item,
                    version: request.version,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use finance::PurchaseRequestDirectory;

    use super::*;

    #[sqlx::test]
    async fn finance_gets_the_number_the_status_the_item_and_the_version_of_the_companys_requests(
        pool: PgPool,
    ) {
        procurement::migrate(&pool).await.unwrap();
        let (company_id, request) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO procurement.purchase_requests
               (id, company_id, year, sequence, requested_on, item, quantity, unit, requested_by,
                status, version, created_at)
             VALUES ($1, $2, 2026, 12, '2026-12-01', 'Cimento', 10, 'bag', 'Ana', 'quoting', 7,
                     now())",
        )
        .bind(request)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let directory = ProcurementPurchaseRequestDirectory::new(pool);

        let found = directory.find(company_id, &[request]).await.unwrap();
        let elsewhere = directory.find(Uuid::now_v7(), &[request]).await.unwrap();

        assert_eq!(
            found,
            [finance::PurchaseRequestInfo {
                id: request,
                number: "012/2026".to_string(),
                status: "quoting".to_string(),
                item: "Cimento".to_string(),
                version: 7,
            }]
        );
        assert!(elsewhere.is_empty());
    }
}
