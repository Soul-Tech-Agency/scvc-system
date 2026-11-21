use std::sync::Arc;

use chrono::{Datelike, Months, NaiveDate, Utc};
use shared_kernel::{Caller, UseCaseError};

use super::super::require_system;
use crate::application::repositories::traits::partition_repository::{
    PartitionRepository, PartitionedTable,
};

const FIRST_MONTH: (i32, u32) = (2026, 11);
const MONTHS_AHEAD: u32 = 2;

pub struct EnsurePartitionsRequest;

pub struct EnsurePartitionsResponse {
    pub created: u64,
}

pub struct EnsurePartitionsUseCase {
    partition_repository: Arc<dyn PartitionRepository>,
}

impl EnsurePartitionsUseCase {
    pub(crate) fn new(partition_repository: Arc<dyn PartitionRepository>) -> Self {
        Self {
            partition_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: EnsurePartitionsRequest,
    ) -> Result<EnsurePartitionsResponse, UseCaseError> {
        let EnsurePartitionsRequest = request;
        require_system(caller)?;

        let existing = self.partition_repository.existing().await?;
        let mut created = 0;
        for month in months_until(Utc::now().date_naive()) {
            for table in PartitionedTable::ALL {
                if existing.contains(&table.partition_name(month)) {
                    continue;
                }
                self.partition_repository.create(table, month).await?;
                created += 1;
            }
        }

        Ok(EnsurePartitionsResponse { created })
    }
}

fn months_until(today: NaiveDate) -> Vec<NaiveDate> {
    let (year, month) = FIRST_MONTH;
    let mut current = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(NaiveDate::MIN);
    let last = NaiveDate::from_ymd_opt(today.year(), today.month(), 1)
        .and_then(|first| first.checked_add_months(Months::new(MONTHS_AHEAD)))
        .unwrap_or(current);
    let mut months = Vec::new();
    while current <= last {
        months.push(current);
        match current.checked_add_months(Months::new(1)) {
            Some(next) => current = next,
            None => break,
        }
    }
    months
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn covers_from_november_2026_to_two_months_ahead() {
        assert_eq!(
            months_until(date(2026, 11, 21)),
            vec![date(2026, 11, 1), date(2026, 12, 1), date(2027, 1, 1)]
        );
    }

    #[test]
    fn keeps_the_old_months_and_crosses_the_year() {
        let months = months_until(date(2027, 12, 31));

        assert_eq!(months.first(), Some(&date(2026, 11, 1)));
        assert_eq!(months.last(), Some(&date(2028, 2, 1)));
        assert_eq!(months.len(), 16);
    }

    #[test]
    fn names_the_partitions_by_table_and_month() {
        assert_eq!(
            PartitionedTable::RequestRecords.partition_name(date(2026, 11, 1)),
            "request_records_2026_11"
        );
        assert_eq!(
            PartitionedTable::ChangeRecords.partition_name(date(2027, 1, 1)),
            "change_records_2027_01"
        );
    }

    #[tokio::test]
    async fn creates_only_the_missing_partitions_and_is_idempotent() {
        let fake = FakeAudit::new();
        fake.state()
            .partitions
            .push("request_records_2026_11".into());
        let usecase = EnsurePartitionsUseCase::new(fake.clone());
        let expected = months_until(Utc::now().date_naive()).len() as u64 * 2 - 1;

        let first = usecase
            .handle(&Caller::system(None), EnsurePartitionsRequest)
            .await
            .unwrap();
        let second = usecase
            .handle(&Caller::system(None), EnsurePartitionsRequest)
            .await
            .unwrap();

        assert_eq!(first.created, expected);
        assert_eq!(second.created, 0);
        let state = fake.state();
        assert!(
            state
                .partitions
                .contains(&"change_records_2026_11".to_string())
        );
        assert_eq!(state.partitions.len() as u64, expected + 1);
    }

    #[tokio::test]
    async fn only_the_system_ensures_partitions() {
        let result = EnsurePartitionsUseCase::new(FakeAudit::new())
            .handle(&user_caller(), EnsurePartitionsRequest)
            .await;

        assert!(is_forbidden(&result));
    }
}
