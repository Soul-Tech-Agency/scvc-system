use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::salary::run::{
    LaunchRunCounts, LaunchSalariesRequest, LaunchSalariesUseCase,
};
use crate::infra::clock::SystemClock;
use crate::infra::database::salary_ledger_repository::PgSalaryLedgerRepository;

/// The salary launcher's daily run (ADR 0015, Decision 4); `app` schedules it daily at
/// 00:05 Brasília and once, 1 minute after startup, under its advisory lock (S4).
pub async fn launch_salaries(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<LaunchRunCounts, UseCaseError> {
    let usecase = LaunchSalariesUseCase::new(
        Arc::new(PgSalaryLedgerRepository::new(pool)),
        Arc::new(SystemClock),
    );
    let response = usecase
        .handle(&Caller::system(request_id), LaunchSalariesRequest)
        .await?;
    Ok(response.data)
}
