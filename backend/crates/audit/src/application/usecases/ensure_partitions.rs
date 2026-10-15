use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::traits::partition_repository::PartitionRepository;
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::month::Month;

pub const MONTHS_AHEAD: usize = 2;

pub struct EnsurePartitionsRequest {
    pub at: DateTime<Utc>,
}

pub struct EnsurePartitionsResponse {
    pub data: usize,
}

pub struct EnsurePartitionsUseCase {
    partition_repository: Arc<dyn PartitionRepository>,
}

impl EnsurePartitionsUseCase {
    pub fn new(partition_repository: Arc<dyn PartitionRepository>) -> Self {
        Self {
            partition_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: EnsurePartitionsRequest,
    ) -> Result<EnsurePartitionsResponse, UseCaseError> {
        require_system(caller)?;

        let months = Month::of(request.at).and_following(MONTHS_AHEAD);
        let created = self.partition_repository.ensure(&months).await?;

        Ok(EnsurePartitionsResponse { data: created })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::partition_repository::FakePartitionRepository;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[tokio::test]
    async fn creates_the_partitions_of_the_current_month_and_the_next_two() {
        let repository = Arc::new(FakePartitionRepository::default());

        let response = EnsurePartitionsUseCase::new(repository.clone())
            .handle(
                &Caller::system(None),
                EnsurePartitionsRequest {
                    at: at("2026-11-15T10:00:00Z"),
                },
            )
            .await
            .unwrap();

        let months: Vec<(i32, u32)> = repository
            .months()
            .iter()
            .map(|month| (month.year(), month.month()))
            .collect();
        assert_eq!(months, [(2026, 11), (2026, 12), (2027, 1)]);
        assert_eq!(response.data, 6);
    }

    #[tokio::test]
    async fn creates_only_the_missing_ones() {
        let repository = Arc::new(FakePartitionRepository::default());
        let usecase = EnsurePartitionsUseCase::new(repository.clone());

        usecase
            .handle(
                &Caller::system(None),
                EnsurePartitionsRequest {
                    at: at("2026-10-15T10:00:00Z"),
                },
            )
            .await
            .unwrap();
        let next_month = usecase
            .handle(
                &Caller::system(None),
                EnsurePartitionsRequest {
                    at: at("2026-11-01T00:00:00Z"),
                },
            )
            .await
            .unwrap();

        assert_eq!(next_month.data, 2);
        assert_eq!(repository.months().len(), 4);
    }

    #[tokio::test]
    async fn only_the_system_creates_partitions() {
        let repository = Arc::new(FakePartitionRepository::default());

        assert!(matches!(
            EnsurePartitionsUseCase::new(repository.clone())
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    EnsurePartitionsRequest { at: Utc::now() },
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(repository.months().is_empty());
    }
}
