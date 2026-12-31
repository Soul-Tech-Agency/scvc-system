use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::value_left::ValueLeft;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadWatch {
    pub contract_id: Uuid,
    /// Grams loaded above the quantity; 0 or less when there are none.
    pub over: i64,
    /// Grams of the loads dated outside the delivery period.
    pub outside: i64,
    pub last_load: Option<NaiveDate>,
    pub over_seen: i64,
    pub outside_seen: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub contract_id: Uuid,
    pub kind: ContractKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub removed_by: Uuid,
    pub removed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContractFilter {
    pub kind: Option<ContractKind>,
    pub partner_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub payment_modality: Option<PaymentModality>,
    pub open: Option<bool>,
    pub number: Option<String>,
    pub broker_id: Option<Uuid>,
    pub signed: Option<bool>,
    pub complete: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContractTotals {
    /// Grams. In a contract by value, reversed loads count neither here nor in any other figure.
    pub delivered: i64,
    /// Cents: the gross value of the priced loads, each rounded once.
    pub delivered_value: i64,
    pub priced_quantity: i64,
    pub average_price: Option<i64>,
    pub fixed: i64,
    pub fixation_average_price: Option<i64>,
    pub unpriced_delivered: i64,
    pub covered: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AggregateFigure {
    pub quantity: i64,
    pub unpriced_quantity: i64,
    pub value: Option<i64>,
}

impl AggregateFigure {
    pub const ZERO: Self = Self {
        quantity: 0,
        unpriced_quantity: 0,
        value: Some(0),
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractGroupTotals {
    pub harvest_id: Uuid,
    pub product_id: Uuid,
    pub kind: ContractKind,
    pub open: bool,
    pub contracted: AggregateFigure,
    pub to_move: AggregateFigure,
    /// The contracts by value, which add nothing to the figures above.
    pub by_value: ValueLeft,
}

#[async_trait]
pub trait ContractRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Contract>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Contract>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
        page: &PageRequest,
    ) -> Result<Page<Contract>, RepositoryError>;

    async fn totals(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, ContractTotals>, RepositoryError>;

    async fn aggregate(
        &self,
        company_id: Uuid,
        filter: &ContractFilter,
    ) -> Result<Vec<ContractGroupTotals>, RepositoryError>;

    /// Who tolerated the difference of each contract, when, and how much was missing then (grams,
    /// or cents by value); the others are absent.
    async fn tolerances(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Stamp, i64)>, RepositoryError>;

    /// The percentage each contract tolerates missing, in hundredths; the others are absent.
    async fn tolerance_percents(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i32>, RepositoryError>;

    /// Every open contract of the company, with what the notices need.
    async fn load_watch(&self, company_id: Uuid) -> Result<Vec<LoadWatch>, RepositoryError>;

    /// Contracts removed since `since` whose notice nobody marked as seen.
    async fn unseen_removals(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<Vec<Removal>, RepositoryError>;

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError>;

    /// The open, not removed sale contracts by quantity of the product and harvest of which the
    /// buyer is a buyer (principal or additional), by `delivery_from`, `created_at`, `id`, at most `limit`.
    async fn sale_candidates(
        &self,
        company_id: Uuid,
        buyer_id: Uuid,
        product_id: Uuid,
        harvest_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Contract>, RepositoryError>;

    async fn sale_buyers(&self, company_id: Uuid, id: Uuid) -> Result<Vec<Uuid>, RepositoryError>;

    async fn highest_sequence(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        year: i32,
    ) -> Result<Option<i64>, RepositoryError>;

    async fn number_taken(
        &self,
        company_id: Uuid,
        kind: ContractKind,
        number: &ContractNumber,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;
}
