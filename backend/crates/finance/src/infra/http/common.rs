use std::sync::Arc;

use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::storage::FileStorage;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::brokerage::{RateInput, RateValueInput};
use crate::application::usecases::{Labels, Ports, Repositories};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_rate::CommissionRate;

pub struct Finance {
    pub repositories: Repositories,
    pub ports: Ports,
    pub file_storage: Arc<dyn FileStorage>,
    pub competence:
        Arc<dyn crate::application::repositories::traits::competence_mover::CompetenceMover>,
}

pub type FinanceState = State<Arc<Finance>>;

pub fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TitleSummaryData {
    #[schema(required = true)]
    pub title_id: Option<Uuid>,
    #[schema(required = true)]
    pub title_description: Option<String>,
    #[schema(required = true)]
    pub title_amount: Option<i64>,
    #[schema(required = true, example = "open")]
    pub title_status: Option<String>,
    #[schema(required = true)]
    pub title_overdue: Option<bool>,
    #[schema(required = true)]
    pub title_next_due_on: Option<NaiveDate>,
    #[schema(required = true)]
    pub title_installments_count: Option<usize>,
    #[schema(required = true)]
    pub title_has_settlements: Option<bool>,
}

impl TitleSummaryData {
    pub fn of(title: Option<&Title>) -> Self {
        Self {
            title_id: title.map(Title::id),
            title_description: title.map(|title| title.description().to_string()),
            title_amount: title.map(Title::amount),
            title_status: title.map(|title| title.status().as_str().to_string()),
            title_overdue: title.map(|title| title.is_overdue(today())),
            title_next_due_on: title.and_then(Title::next_due_on),
            title_installments_count: title.map(|title| title.installments().len()),
            title_has_settlements: title.map(Title::has_settlements),
        }
    }

    pub fn from_labels(labels: &Labels, origin_id: Uuid) -> Self {
        Self::of(labels.title_of(origin_id))
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ContractSummaryData {
    #[schema(required = true)]
    pub contract_id: Option<Uuid>,
    #[schema(required = true, example = "004/2026")]
    pub contract_number: Option<String>,
    #[schema(required = true, example = "purchase")]
    pub contract_kind: Option<String>,
    #[schema(required = true)]
    pub contract_partner_name: Option<String>,
    #[schema(required = true)]
    pub contract_quantity: Option<i64>,
    #[schema(required = true, example = "to_be_fixed")]
    pub contract_pricing: Option<String>,
    #[schema(required = true)]
    pub contract_price_per_sack: Option<i64>,
    #[schema(required = true)]
    pub contract_premium: Option<i64>,
    #[schema(required = true, example = "on_fixation")]
    pub contract_payment_modality: Option<String>,
}

impl ContractSummaryData {
    pub fn of(contract_id: Option<Uuid>, labels: &Labels) -> Self {
        let contract = contract_id.and_then(|id| labels.contract(id));
        Self {
            contract_id,
            contract_number: contract
                .and_then(|contract| contract.number())
                .map(|number| number.as_str().to_string()),
            contract_kind: contract.map(|contract| contract.kind().as_str().to_string()),
            contract_partner_name: contract
                .and_then(|contract| labels.partner(contract.partner_id()))
                .map(str::to_string),
            contract_quantity: contract.map(|contract| contract.quantity()),
            contract_pricing: contract.map(|contract| contract.pricing().as_str().to_string()),
            contract_price_per_sack: contract
                .and_then(|contract| contract.pricing().price_per_sack()),
            contract_premium: contract.and_then(|contract| contract.premium()),
            contract_payment_modality: contract
                .map(|contract| contract.payment().modality().as_str().to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(untagged)]
pub enum RateValueData {
    #[schema(example = 10)]
    Cents(i64),
    #[schema(example = "0.50")]
    Text(String),
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RateBody {
    #[schema(example = "per_sack")]
    kind: String,
    value: Option<RateValueData>,
}

impl RateBody {
    pub fn input(self) -> RateInput {
        RateInput {
            kind: self.kind,
            value: self.value.map(|value| match value {
                RateValueData::Cents(cents) => RateValueInput::Cents(cents),
                RateValueData::Text(text) => RateValueInput::Text(text),
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RateData {
    #[schema(example = "per_sack")]
    kind: String,
    value: RateValueData,
}

impl RateData {
    pub fn of(rate: CommissionRate) -> Self {
        Self {
            kind: rate.kind().as_str().to_string(),
            value: match rate.as_decimal() {
                Some(decimal) => RateValueData::Text(decimal),
                None => RateValueData::Cents(rate.stored_value()),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DeliveryCommissionData {
    id: Uuid,
    #[schema(required = true, example = 5_000)]
    value: Option<i64>,
    #[schema(example = "earned")]
    status: String,
}

impl DeliveryCommissionData {
    pub fn of(labels: &Labels, delivery_id: Uuid) -> Option<Self> {
        labels.commission_of(delivery_id).map(|commission| Self {
            id: commission.id(),
            value: commission.value(),
            status: commission.status().as_str().to_string(),
        })
    }
}
