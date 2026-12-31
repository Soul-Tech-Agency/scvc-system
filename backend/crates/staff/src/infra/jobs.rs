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
use crate::application::usecases::time_clock::clear_invitations::{
    ClearInvitationsRequest, ClearInvitationsUseCase,
};
use crate::infra::clock::SystemClock;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::salary_ledger_repository::PgSalaryLedgerRepository;
use crate::infra::database::termination_repository::PgTerminationRepository;
use crate::infra::database::time_clock_invitation_repository::PgTimeClockInvitationRepository;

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

/// Deletes the invitations to the time clock that nobody can use any more; `app` runs it daily.
pub async fn clear_time_clock_invitations(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = ClearInvitationsUseCase::new(
        Arc::new(PgTimeClockInvitationRepository::new(pool)),
        Arc::new(SystemClock),
    );
    let response = usecase
        .handle(&Caller::system(request_id), ClearInvitationsRequest)
        .await?;
    Ok(usize::try_from(response.data).unwrap_or(usize::MAX))
}
