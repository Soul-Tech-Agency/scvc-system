use std::sync::Arc;

use shared_kernel::{Caller, RunFailures, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::usecases::employee::publish_terminations::{
    PublishTerminationsRequest, PublishTerminationsUseCase, TerminationRunCounts,
};
use crate::application::usecases::salary::run::{
    LaunchRunCounts, LaunchSalariesRequest, LaunchSalariesUseCase,
};
use crate::infra::clock::SystemClock;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::salary_ledger_repository::PgSalaryLedgerRepository;
use crate::infra::database::termination_repository::PgTerminationRepository;

/// The salary launcher's daily run (ADR 0015, Decision 4); `app` schedules it daily at
/// 00:05 Brasília and once, 1 minute after startup, under its advisory lock (S4).
pub async fn launch_salaries(
    pool: PgPool,
    finance: Arc<dyn FinanceDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    request_id: Option<Uuid>,
) -> Result<LaunchRunCounts, UseCaseError> {
    let usecase = LaunchSalariesUseCase::new(
        Arc::new(PgSalaryLedgerRepository::new(pool.clone())),
        Arc::new(PgEmployeeRepository::new(pool)),
        finance,
        companies,
        Arc::new(SystemClock),
    );
    let response = usecase
        .handle(&Caller::system(request_id), LaunchSalariesRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data)
}

/// The daily run that publishes `EmployeeTerminated` (#88); `app` schedules it daily at 00:05
/// Brasília and once, 1 minute after startup, under its advisory lock.
pub async fn publish_terminations(
    pool: PgPool,
    companies: Arc<dyn CompanyDirectory>,
    request_id: Option<Uuid>,
) -> Result<TerminationRunCounts, UseCaseError> {
    let usecase = PublishTerminationsUseCase::new(
        Arc::new(PgTerminationRepository::new(pool)),
        companies,
        Arc::new(SystemClock),
    );
    let response = usecase
        .handle(&Caller::system(request_id), PublishTerminationsRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data)
}
