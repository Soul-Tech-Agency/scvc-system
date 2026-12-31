use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

/// ADR 0032 D3.4: inventory's view of finance's harvest closings in force.
pub struct FinanceHarvestClosingDirectory {
    pool: PgPool,
}

impl FinanceHarvestClosingDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::HarvestClosingDirectory for FinanceHarvestClosingDirectory {
    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            finance::find_harvests_with_closing_in_force(&self.pool, company_id, harvest_ids)
                .await?,
        )
    }

    async fn all_in_force(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(finance::find_closed_harvest_ids(&self.pool, company_id).await?)
    }

    /// Nothing is known until `finance` answers it (#175, slice 2).
    async fn stock_kept(
        &self,
        _company_id: Uuid,
        _harvest_ids: &[Uuid],
    ) -> Result<HashMap<(Uuid, Uuid), i64>, UseCaseError> {
        Ok(HashMap::new())
    }
}

#[cfg(test)]
mod tests {
    use inventory::HarvestClosingDirectory;

    use super::*;

    async fn closing(
        pool: &PgPool,
        company_id: Uuid,
        harvest_id: Uuid,
        partial: bool,
        reopened: bool,
    ) {
        sqlx::query(
            "INSERT INTO finance.harvest_closings
               (id, company_id, harvest_id, closed_at, closed_by, partial, reopened_at, reopened_by, reopen_reason)
             VALUES ($1, $2, $3, now(), $4, $5,
                     CASE WHEN $6 THEN now() END, CASE WHEN $6 THEN $4 END, CASE WHEN $6 THEN 'Ajuste' END)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(harvest_id)
        .bind(Uuid::now_v7())
        .bind(partial)
        .bind(reopened)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test]
    async fn a_closing_in_force_full_or_partial_counts_and_a_reopened_one_does_not(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let (full, partial, reopened, other_company, untouched) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        closing(&pool, company_id, full, false, false).await;
        closing(&pool, company_id, partial, true, false).await;
        closing(&pool, company_id, reopened, false, true).await;
        closing(&pool, Uuid::now_v7(), other_company, false, false).await;

        let directory = FinanceHarvestClosingDirectory::new(pool);
        let mut all = directory.all_in_force(company_id).await.unwrap();
        all.sort();
        let mut closed = directory
            .in_force(
                company_id,
                &[full, partial, reopened, other_company, untouched],
            )
            .await
            .unwrap();
        closed.sort();

        let mut expected = vec![full, partial];
        expected.sort();
        assert_eq!(closed, expected);
        assert_eq!(all, expected);
    }
}
