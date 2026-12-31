use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::Serialize;
use shared_kernel::http::ErrorBody;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use super::settings::ShareholderData;
use crate::application::usecases::receiving_capacity::{
    AccountBalance, MissingBoardPrice, ProductCapacity, ReceivingCapacity,
    ReceivingCapacityRequest, ReceivingCapacityUseCase, ServiceClientGrain, ThirdPartyGrain,
};
use crate::enterprise::value_objects::payment_terms::PaymentTerms;

#[derive(Debug, Serialize, ToSchema)]
pub struct AccountBalanceData {
    account_id: Uuid,
    #[schema(example = "Banco do Brasil")]
    account_name: String,
    #[schema(example = 35_000_000)]
    balance: i64,
}

impl From<AccountBalance> for AccountBalanceData {
    fn from(account: AccountBalance) -> Self {
        Self {
            account_id: account.account_id,
            account_name: account.account_name,
            balance: account.balance,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ThirdPartyGrainData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 120_000_000)]
    quantity: i64,
    #[schema(required = true)]
    board_price_id: Option<Uuid>,
    #[schema(required = true, example = 12_000)]
    price_per_sack: Option<i64>,
    #[schema(required = true, example = 24_000_000)]
    value: Option<i64>,
}

impl From<ThirdPartyGrain> for ThirdPartyGrainData {
    fn from(grain: ThirdPartyGrain) -> Self {
        Self {
            product_id: grain.product_id,
            product_name: grain.product_name,
            quantity: grain.quantity,
            board_price_id: grain.board_price_id,
            price_per_sack: grain.price_per_sack,
            value: grain.value,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceClientData {
    partner_id: Uuid,
    #[schema(required = true, example = "Prado Cereais")]
    partner_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 300_000_000)]
    quantity: i64,
}

impl From<ServiceClientGrain> for ServiceClientData {
    fn from(client: ServiceClientGrain) -> Self {
        Self {
            partner_id: client.partner_id,
            partner_name: client.partner_name,
            product_id: client.product_id,
            product_name: client.product_name,
            quantity: client.quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProductCapacityData {
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(example = 12_000)]
    price_per_sack: i64,
    #[schema(example = 281_000_000)]
    quantity: i64,
}

impl From<ProductCapacity> for ProductCapacityData {
    fn from(product: ProductCapacity) -> Self {
        Self {
            product_id: product.product_id,
            product_name: product.product_name,
            price_per_sack: product.price_per_sack,
            quantity: product.quantity,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MissingBoardPriceData {
    product_id: Uuid,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
}

impl From<MissingBoardPrice> for MissingBoardPriceData {
    fn from(missing: MissingBoardPrice) -> Self {
        Self {
            product_id: missing.product_id,
            product_name: missing.product_name,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentTermsData {
    #[schema(example = 2)]
    buyer_days: i32,
    #[schema(example = 3)]
    producer_days: i32,
    buyer_pays_on: NaiveDate,
    producer_paid_on: NaiveDate,
    #[schema(example = 1)]
    slack_days: i32,
    risk: bool,
}

impl From<PaymentTerms> for PaymentTermsData {
    fn from(terms: PaymentTerms) -> Self {
        Self {
            buyer_days: terms.buyer_days,
            producer_days: terms.producer_days,
            buyer_pays_on: terms.buyer_pays_on,
            producer_paid_on: terms.producer_paid_on,
            slack_days: terms.slack_days,
            risk: terms.risk,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceivingCapacityData {
    accounts: Vec<AccountBalanceData>,
    #[schema(example = 50_000_000)]
    cash: i64,
    /// With `cash_on_cards`, the two parts of `cash`: the first less the second. Both `null`
    /// without `account:read`
    #[schema(required = true)]
    cash_in_accounts: Option<i64>,
    /// What the cards owe, card by card, never below zero
    #[schema(required = true)]
    cash_on_cards: Option<i64>,
    /// What is left of the customers' credits: in `cash`, but theirs to use or get back
    customer_credits: i64,
    #[schema(example = 6_000_000)]
    receivable_titles: i64,
    #[schema(example = 24_200_000)]
    contracts_to_deliver: i64,
    #[schema(example = 30_200_000)]
    receivable: i64,
    producer_payable_titles: i64,
    #[schema(required = true)]
    pending_purchases_value: Option<i64>,
    #[schema(required = true)]
    producer_payables: Option<i64>,
    shareholders: Vec<ShareholderData>,
    service_clients: Vec<ServiceClientData>,
    third_party: Vec<ThirdPartyGrainData>,
    #[schema(required = true, example = 56_200_000)]
    capacity: Option<i64>,
    #[schema(required = true)]
    per_product: Option<Vec<ProductCapacityData>>,
    #[schema(required = true)]
    no_cash: Option<bool>,
    missing_board_prices: Vec<MissingBoardPriceData>,
    #[schema(required = true)]
    terms: Option<PaymentTermsData>,
}

impl From<ReceivingCapacity> for ReceivingCapacityData {
    fn from(figures: ReceivingCapacity) -> Self {
        Self {
            accounts: figures.accounts.into_iter().map(Into::into).collect(),
            cash: figures.cash,
            cash_in_accounts: figures.cash_in_accounts,
            cash_on_cards: figures.cash_on_cards,
            customer_credits: figures.customer_credits,
            receivable_titles: figures.receivable_titles,
            contracts_to_deliver: figures.contracts_to_deliver,
            receivable: figures.receivable,
            producer_payable_titles: figures.producer_payable_titles,
            pending_purchases_value: figures.pending_purchases_value,
            producer_payables: figures.producer_payables,
            shareholders: figures
                .shareholders
                .iter()
                .map(ShareholderData::from)
                .collect(),
            service_clients: figures
                .service_clients
                .into_iter()
                .map(Into::into)
                .collect(),
            third_party: figures.third_party.into_iter().map(Into::into).collect(),
            capacity: figures.capacity,
            per_product: figures
                .per_product
                .map(|list| list.into_iter().map(Into::into).collect()),
            no_cash: figures.no_cash,
            missing_board_prices: figures
                .missing_board_prices
                .into_iter()
                .map(Into::into)
                .collect(),
            terms: figures.terms.map(Into::into),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReceivingCapacityBody {
    data: ReceivingCapacityData,
}

#[utoipa::path(
    get,
    path = "/finance/reports/receiving-capacity",
    operation_id = "finance_receiving_capacity",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "How much grain the company can still receive from third parties, computed now: `cash` (every account not removed, each in `accounts`) − `customer_credits` (what is left of the customers' credits) + `receivable` (`receivable_titles`, the open amount of the receivables of sales and fixations, plus `contracts_to_deliver`, the open sale contracts' priced quantity still to deliver and what is left of the value of those by value) − `producer_payables` (`producer_payable_titles`, the open payables of purchases, plus `pending_purchases_value`, the purchases without a price at the lousa in effect) − the value of `third_party` (per grain product, the balances of every harvest and sem safra whose owner is neither the company, nor a sócio, nor the client of an open service contract of that product, at the lousa in effect). `service_clients` lists, per client and product, the grams left out of `third_party` because of an open service contract (balances above 0 of every harvest and sem safra, never valued), by product name, then client name; empty when there is none. `per_product` is the `capacity` in grams at each lousa in effect; `no_cash` is true when `capacity` is below 0. While `missing_board_prices` lists a product with third-party grain or a purchase without a price and no lousa in effect, `capacity`, `per_product`, and `no_cash` are `null` (and `pending_purchases_value` and `producer_payables` when that product has a purchase without a price). `terms` is `null` while either payment term isn't set; dates are business days (Monday to Friday) from today in Brasília. Money in cents, quantities in grams", body = ReceivingCapacityBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `receiving_capacity:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn capacity(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<ReceivingCapacityBody>, UseCaseError> {
    let response =
        ReceivingCapacityUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, ReceivingCapacityRequest)
            .await?;
    Ok(Json(ReceivingCapacityBody {
        data: response.data.into(),
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn figures(service_clients: Vec<ServiceClientGrain>) -> ReceivingCapacity {
        ReceivingCapacity {
            accounts: Vec::new(),
            cash: 0,
            cash_in_accounts: None,
            cash_on_cards: None,
            customer_credits: 0,
            receivable_titles: 0,
            contracts_to_deliver: 0,
            receivable: 0,
            producer_payable_titles: 0,
            pending_purchases_value: Some(0),
            producer_payables: Some(0),
            shareholders: Vec::new(),
            service_clients,
            third_party: Vec::new(),
            capacity: Some(0),
            per_product: Some(Vec::new()),
            no_cash: Some(false),
            missing_board_prices: Vec::new(),
            terms: None,
        }
    }

    #[test]
    fn the_answer_serializes_the_service_clients_left_out() {
        let (partner_id, product_id) = (Uuid::now_v7(), Uuid::now_v7());
        let body = ReceivingCapacityBody {
            data: figures(vec![ServiceClientGrain {
                partner_id,
                partner_name: Some("Prado Cereais".to_string()),
                product_id,
                product_name: None,
                quantity: 300_000_000,
            }])
            .into(),
        };

        let value = serde_json::to_value(&body).unwrap();

        assert_eq!(
            value["data"]["service_clients"],
            json!([{
                "partner_id": partner_id,
                "partner_name": "Prado Cereais",
                "product_id": product_id,
                "product_name": null,
                "quantity": 300_000_000,
            }])
        );
    }

    #[test]
    fn the_service_clients_are_an_empty_list_when_there_is_none() {
        let body = ReceivingCapacityBody {
            data: figures(Vec::new()).into(),
        };

        let value = serde_json::to_value(&body).unwrap();

        assert_eq!(value["data"]["service_clients"], json!([]));
    }
}
