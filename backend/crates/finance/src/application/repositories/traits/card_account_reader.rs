use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::enterprise::entities::card_conversion::Reading;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;

/// The card accounts with no bills of a company, and the company's two figures that a conversion
/// moves, all of one moment.
#[derive(Debug, Clone)]
pub struct CardAccounts {
    /// "Saldo das contas".
    pub accounts_balance: i64,
    /// "A pagar em aberto".
    pub open_payables: i64,
    /// The kind of each account not removed.
    pub kinds: HashMap<Uuid, AccountKind>,
    pub cards: Vec<CardAccount>,
}

#[derive(Debug, Clone)]
pub struct CardAccount {
    pub id: Uuid,
    pub name: String,
    pub opening_on: NaiveDate,
    pub last_closed_month: Option<NaiveDate>,
    /// The first day after the last month closed on the account, or its opening date.
    pub starts_on: NaiveDate,
    /// The balance before `starts_on`.
    pub starting_balance: i64,
    pub balance: i64,
    /// From `starts_on` on, by date.
    pub movements: Vec<CardMovement>,
}

#[derive(Debug, Clone)]
pub struct CardMovement {
    pub transaction_id: Uuid,
    pub occurred_on: NaiveDate,
    pub direction: CashDirection,
    pub amount: i64,
    pub description: String,
    pub reading: Reading,
}

/// Reads and never writes: the preview has no other way to the database.
#[async_trait]
pub trait CardAccountReader: Send + Sync {
    async fn read(
        &self,
        company_id: Uuid,
        today: NaiveDate,
    ) -> Result<CardAccounts, RepositoryError>;
}
