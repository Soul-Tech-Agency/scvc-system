use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::ensure_partitions::{
    EnsurePartitionsRequest, EnsurePartitionsUseCase,
};
use crate::infra::database::partition_repository::PgPartitionRepository;

pub async fn ensure_partitions(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = EnsurePartitionsUseCase::new(Arc::new(PgPartitionRepository::new(pool)));
    let response = usecase
        .handle(
            &Caller::system(request_id),
            EnsurePartitionsRequest { at: Utc::now() },
        )
        .await?;
    Ok(response.data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn creates_the_partitions_of_three_months_once(pool: PgPool) {
        migrate(&pool).await;

        let created = ensure_partitions(pool.clone(), None).await.unwrap();
        let again = ensure_partitions(pool, None).await.unwrap();

        assert_eq!(created, 6);
        assert_eq!(again, 0);
    }
}
