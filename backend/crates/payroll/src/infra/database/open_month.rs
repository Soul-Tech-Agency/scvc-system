use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::period_lock::share_periods;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::ports::closed_months::{ClosedMonths, month_closed};

/// For who only reads: it can't ask about the month, so any write fails.
pub(crate) struct ReadsOnly;

#[async_trait]
impl ClosedMonths for ReadsOnly {
    async fn closed(
        &self,
        _company_id: Uuid,
        _months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        Err(RepositoryError::Unexpected(
            "a read-only payroll repository was asked to write".into(),
        ))
    }
}

/// ADR 0045 D7.4: the write shares the month's key with the close, then asks whether the month
/// is closed. Call it before the transaction takes any other lock.
pub(super) async fn ensure_open(
    conn: &mut PgConnection,
    closed_months: &dyn ClosedMonths,
    company_id: Uuid,
    month: NaiveDate,
) -> Result<(), RepositoryError> {
    share_periods(conn, &[(company_id, month)]).await?;
    if closed_months
        .closed(company_id, &[month])
        .await?
        .contains(&month)
    {
        return Err(month_closed(month));
    }
    Ok(())
}
