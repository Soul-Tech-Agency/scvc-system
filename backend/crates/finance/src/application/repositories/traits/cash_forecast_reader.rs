use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

/// Cents still open, to receive and to pay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForecastAmounts {
    pub receivable: i64,
    pub payable: i64,
}

/// What waits for a price or for a delivery: how many records, never a value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForecastPending {
    pub purchases: i64,
    pub sales: i64,
    pub contracts_to_deliver: i64,
    pub contracts_to_receive: i64,
    /// Customers' credits not used nor returned whole yet.
    pub customer_credits: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForecastFigures {
    pub balance: i64,
    /// From today on, by due date.
    pub due: BTreeMap<NaiveDate, ForecastAmounts>,
    /// Due before today.
    pub overdue: ForecastAmounts,
    /// Open amounts of titles whose operation was undone, of any due date.
    pub undone: ForecastAmounts,
    /// What the contracts' advances already took off `due` and `overdue`.
    pub advances: ForecastAmounts,
    /// Something of the payroll was left out, because the caller may not see it.
    pub payroll_hidden: bool,
    pub pending: ForecastPending,
}

/// Reads and never writes: the forecast has no other way to the database.
#[async_trait]
pub trait CashForecastReader: Send + Sync {
    async fn read(
        &self,
        company_id: Uuid,
        today: NaiveDate,
        until: NaiveDate,
        sees_payroll: bool,
        sees_advances: bool,
    ) -> Result<ForecastFigures, RepositoryError>;
}
