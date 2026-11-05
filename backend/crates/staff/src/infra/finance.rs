use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    DirectoryCategory, DirectorySalaryPayment, FinanceDirectory,
};

/// Stands in for the finance directory until `app` passes its adapter to
/// `router_with_finance` (ADR 0015, slice S4): every read fails, so nothing reads as
/// "no category" by mistake. Delete with `router` once S4 is merged.
pub struct UnwiredFinanceDirectory;

fn unwired() -> UseCaseError {
    UseCaseError::Gateway {
        service: "finance",
        source: "the finance directory is not wired yet".into(),
    }
}

#[async_trait]
impl FinanceDirectory for UnwiredFinanceDirectory {
    async fn categories(
        &self,
        _company_id: Uuid,
        _ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectoryCategory>, UseCaseError> {
        Err(unwired())
    }

    async fn salary_payment_months(
        &self,
        _company_id: Uuid,
        _partner_ids: &[Uuid],
        _months: &[NaiveDate],
    ) -> Result<HashSet<(Uuid, NaiveDate)>, UseCaseError> {
        Err(unwired())
    }

    async fn salary_payments(
        &self,
        _company_id: Uuid,
        _launch_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DirectorySalaryPayment>, UseCaseError> {
        Err(unwired())
    }
}
