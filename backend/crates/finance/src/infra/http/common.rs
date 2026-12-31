use std::sync::Arc;

use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::storage::FileStorage;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::repositories::traits::card_repository::CardLabel;
use crate::application::usecases::brokerage::{RateInput, RateValueInput};
use crate::application::usecases::{Labels, Ports, Repositories};
use crate::enterprise::entities::title::{Title, title_status};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::value_left::ValueLeft;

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

/// The card of a payment or a statement line (ADR 0053 D3); its last digits come only from `/cards`
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PaymentCardData {
    pub id: Uuid,
    #[schema(example = "Cartão Exemplo")]
    pub name: String,
    #[schema(example = "debit")]
    pub kind: String,
}

impl From<&CardLabel> for PaymentCardData {
    fn from(label: &CardLabel) -> Self {
        Self {
            id: label.id,
            name: label.name.clone(),
            kind: label.kind.as_str().to_string(),
        }
    }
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
    /// Closed with no money: everything settled on it came from an encontro de contas
    #[schema(required = false)]
    pub title_offset_only: bool,
    /// What an encontro de contas settled of it
    #[schema(required = false)]
    pub title_encontro_amount: i64,
}

impl TitleSummaryData {
    /// `live_not_charged` and `reversed`: the title's live "Não cobrar" and reversed sums, for its
    /// status (#140 W-8 (a)).
    pub fn of(title: Option<&Title>, live_not_charged: i64, reversed: i64, encontro: i64) -> Self {
        Self {
            title_id: title.map(Title::id),
            title_description: title.map(|title| title.description().to_string()),
            title_amount: title.map(Title::amount),
            title_status: title
                .map(|title| title_status(title, live_not_charged, reversed).to_string()),
            title_overdue: title.map(|title| title.is_overdue(today())),
            title_next_due_on: title.and_then(Title::next_due_on),
            title_installments_count: title.map(|title| title.installments().len()),
            title_has_settlements: title.map(Title::has_settlements),
            title_offset_only: title
                .is_some_and(|title| offset_only(title, live_not_charged, reversed, encontro)),
            title_encontro_amount: encontro,
        }
    }

    pub fn from_labels(labels: &Labels, origin_id: Uuid) -> Self {
        let title = labels.title_of(origin_id);
        Self::of(
            title,
            title.map_or(0, |title| labels.not_charged_share(title.id(), None)),
            title.map_or(0, |title| labels.reversed_share(title.id(), None)),
            title.map_or(0, |title| labels.encontro_share(title.id(), None)),
        )
    }
}

/// ADR 0048 D10.3: settled, and nothing of what settled it was money.
pub fn offset_only(title: &Title, live_not_charged: i64, reversed: i64, encontro: i64) -> bool {
    title_status(title, live_not_charged, reversed) == "settled"
        && title.settled() - live_not_charged - reversed == encontro
}

/// A fixation's receivable ignores "Não cobrar" in its status, but that is no money either.
pub fn fixation_offset_only(title: &Title, labels: &Labels) -> bool {
    let encontro = labels.encontro_share(title.id(), None);
    encontro > 0
        && fixation_title_status(title, labels) == "settled"
        && title.settled()
            == encontro
                + labels.not_charged_share(title.id(), None)
                + labels.reversed_share(title.id(), None)
}

/// The status of a fixation's receivable: what a reversal took from it is not received money.
pub fn fixation_title_status(title: &Title, labels: &Labels) -> &'static str {
    title_status(title, 0, labels.reversed_share(title.id(), None))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ValueLeftData {
    #[schema(example = 1)]
    contracts: i64,
    #[schema(example = 6_400_000)]
    value: i64,
}

impl From<ValueLeft> for ValueLeftData {
    fn from(left: ValueLeft) -> Self {
        Self {
            contracts: left.contracts,
            value: left.value,
        }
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
    /// The partner `contract_partner_name` names.
    pub contract_partner_id: Option<Uuid>,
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
            contract_partner_id: contract
                .map(|contract| contract.partner_id())
                .filter(|partner| labels.partner(*partner).is_some()),
            contract_partner_name: contract
                .and_then(|contract| labels.partner(contract.partner_id()))
                .map(str::to_string),
            contract_quantity: contract.and_then(|contract| contract.quantity()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
    use crate::application::usecases::{LabelIds, load_labels};
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    #[tokio::test]
    async fn an_operation_whose_title_is_fully_not_charged_reports_not_charged() {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let title = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Freight(freight.id()))
            .unwrap();
        not_charge(&kit, &title, title.amount()).await;
        let labels = load_labels(
            &kit.repositories,
            &kit.ports,
            kit.company_id,
            LabelIds {
                titles: vec![TitleOrigin::Freight(freight.id())],
                ..LabelIds::default()
            },
        )
        .await
        .unwrap();

        let summary = TitleSummaryData::from_labels(&labels, freight.id());

        assert_eq!(summary.title_status.as_deref(), Some("not_charged"));
    }
}
