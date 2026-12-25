use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use crate::application::usecases::Labels;
use crate::application::usecases::partner_contract::PartnerContractView;
use crate::application::usecases::partner_contract::close::{
    ClosePartnerContractRequest, ClosePartnerContractUseCase,
};
use crate::application::usecases::partner_contract::eligible_sellers::{
    ListEligibleSellersRequest, ListEligibleSellersUseCase,
};
use crate::application::usecases::partner_contract::get::{
    GetPartnerContractRequest, GetPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::linkable::{
    LinkablePartnerContractsRequest, LinkablePartnerContractsUseCase,
};
use crate::application::usecases::partner_contract::list::{
    ListPartnerContractsRequest, ListPartnerContractsUseCase,
};
use crate::application::usecases::partner_contract::next_number::{
    NextPartnerContractNumberRequest, NextPartnerContractNumberUseCase,
};
use crate::application::usecases::partner_contract::register::{
    RegisterPartnerContractRequest, RegisterPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::remove::{
    RemovePartnerContractRequest, RemovePartnerContractUseCase,
};
use crate::application::usecases::partner_contract::reopen::{
    ReopenPartnerContractRequest, ReopenPartnerContractUseCase,
};
use crate::application::usecases::partner_contract::seller_balance::{
    PartnerContractSellerBalanceRequest, PartnerContractSellerBalanceUseCase,
};
use crate::application::usecases::partner_contract::sellers::{
    ListPartnerContractSellersRequest, ListPartnerContractSellersUseCase,
};
use crate::application::usecases::partner_contract::update::{
    UpdatePartnerContractRequest, UpdatePartnerContractUseCase,
};
use crate::enterprise::entities::partner_contract::LABEL;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterPartnerContractBody {
    #[schema(example = "004/2026")]
    number: Option<String>,
    seller_id: Uuid,
    buyer_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    #[schema(example = 60_000_000)]
    quantity: i64,
    #[schema(example = 13_000)]
    price_per_sack: i64,
    #[schema(example = "2026-03-01")]
    delivery_from: NaiveDate,
    #[schema(example = "2026-05-31")]
    delivery_until: NaiveDate,
    notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePartnerContractBody {
    version: i64,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "CT-7781")]
    number: Option<Option<String>>,
    buyer_id: Option<Uuid>,
    quantity: Option<i64>,
    price_per_sack: Option<i64>,
    delivery_from: Option<NaiveDate>,
    delivery_until: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerContractVersionBody {
    version: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartnerContractVersionQuery {
    version: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractLoadData {
    withdrawal_id: Uuid,
    withdrawn_on: NaiveDate,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "T-0042")]
    ticket_scale_code: Option<String>,
    quantity: i64,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2024/25")]
    harvest_name: Option<String>,
    harvest_differs: bool,
    #[schema(example = "pending")]
    fee_status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractData {
    id: Uuid,
    #[schema(example = "Contrato de sócio")]
    label: &'static str,
    #[schema(example = "001/2026")]
    number: String,
    #[schema(example = "open")]
    status: &'static str,
    seller_id: Uuid,
    #[schema(required = true, example = "Marco")]
    seller_name: Option<String>,
    seller_is_shareholder: bool,
    buyer_id: Uuid,
    #[schema(required = true, example = "Trading Y")]
    buyer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Milho")]
    product_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Milho 2026")]
    harvest_name: Option<String>,
    quantity: i64,
    price_per_sack: i64,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    #[schema(required = true)]
    notes: Option<String>,
    delivered: i64,
    to_deliver: i64,
    over_delivered: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    loads: Option<Vec<PartnerContractLoadData>>,
    /// Every attachment, removed ones included, in the order they were sent; with `loads`
    #[serde(skip_serializing_if = "Option::is_none")]
    attachments: Option<Vec<super::partner_contract_attachment::PartnerContractAttachmentData>>,
    #[schema(required = true)]
    closed_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    closed_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    version: i64,
}

impl PartnerContractData {
    fn new(view: &PartnerContractView, labels: &Labels) -> Self {
        let contract = &view.contract;
        Self {
            id: contract.id(),
            label: LABEL,
            number: contract.number().as_str().to_string(),
            status: contract.status(),
            seller_id: contract.seller_id(),
            seller_name: labels.partner(contract.seller_id()).map(str::to_string),
            seller_is_shareholder: view.seller_is_shareholder,
            buyer_id: contract.buyer_id(),
            buyer_name: labels.partner(contract.buyer_id()).map(str::to_string),
            product_id: contract.product_id(),
            product_name: labels
                .product(contract.product_id())
                .map(|product| product.name.clone()),
            harvest_id: contract.harvest_id(),
            harvest_name: labels.harvest(contract.harvest_id()).map(str::to_string),
            quantity: contract.quantity(),
            price_per_sack: contract.price_per_sack(),
            delivery_from: contract.delivery_from(),
            delivery_until: contract.delivery_until(),
            notes: contract.notes().map(str::to_string),
            delivered: view.delivered,
            to_deliver: view.to_deliver(),
            over_delivered: view.over_delivered(),
            loads: view.loads.as_ref().map(|loads| {
                loads
                    .iter()
                    .map(|load| PartnerContractLoadData {
                        withdrawal_id: load.withdrawal_id,
                        withdrawn_on: load.withdrawn_on,
                        ticket_id: load.ticket_id,
                        ticket_scale_code: load
                            .ticket_id
                            .and_then(|id| labels.ticket(id))
                            .map(str::to_string),
                        quantity: load.quantity,
                        harvest_id: load.harvest_id,
                        harvest_name: load
                            .harvest_id
                            .and_then(|id| labels.harvest(id))
                            .map(str::to_string),
                        harvest_differs: load.harvest_id != Some(contract.harvest_id()),
                        fee_status: load.fee_status.as_str().to_string(),
                    })
                    .collect()
            }),
            attachments: view.attachments.as_ref().map(|attachments| {
                attachments
                    .iter()
                    .map(super::partner_contract_attachment::PartnerContractAttachmentData::of_view)
                    .collect()
            }),
            closed_at: contract.closed().map(|stamp| stamp.at),
            closed_by: contract.closed().map(|stamp| stamp.by),
            created_at: contract.created().at,
            version: contract.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractBody {
    data: PartnerContractData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractListBody {
    data: Vec<PartnerContractData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartnerContractListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "open")]
    status: Option<String>,
    seller_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "001/2026")]
    number: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractNumberData {
    #[schema(example = "001/2026")]
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractNumberBody {
    data: PartnerContractNumberData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractSellerData {
    partner_id: Uuid,
    #[schema(required = true, example = "Marco")]
    name: Option<String>,
    is_shareholder: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractSellersBody {
    data: Vec<PartnerContractSellerData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EligibleSellerData {
    partner_id: Uuid,
    #[schema(example = "Marco")]
    name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EligibleSellersBody {
    data: Vec<EligibleSellerData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SellerBalanceQuery {
    seller_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    exclude_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerBalanceData {
    #[schema(example = 90_000_000)]
    balance: i64,
    #[schema(example = 30_000_000)]
    open_to_deliver: i64,
    #[schema(example = 60_000_000)]
    available: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SellerBalanceBody {
    #[schema(required = true)]
    data: Option<SellerBalanceData>,
}

fn body(view: &PartnerContractView, labels: &Labels) -> Json<PartnerContractBody> {
    Json(PartnerContractBody {
        data: PartnerContractData::new(view, labels),
    })
}

const CONTRACT_SHAPE: &str = "A partner contract (contrato de sócio): a sale of a sócio's own grain, kept in the warehouse, to a buyer, in the sócio's name. It is never part of the company's contracts, totals, coverage, or figures. `label` is always \"Contrato de sócio\"; `number` (`NNN/AAAA`) has its own sequence, apart from company contracts. `delivered` is the sum of the linked withdrawals' quantities, `to_deliver` `max(quantity - delivered, 0)`, and `over_delivered` `max(delivered - quantity, 0)`; quantities in grams, `price_per_sack` in cents. `seller_is_shareholder` is false once the seller left the finance settings' sócios; a partner no longer found has its name `null`";

#[utoipa::path(
    post,
    path = "/partner-contracts",
    operation_id = "finance_partner_contract_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterPartnerContractBody,
        description = "The seller must be a current sócio of the finance settings whose partner exists (see `finance_partner_contract_eligible_sellers`); the buyer any partner of the company but the seller; a `Grain` product and a harvest of its crop; a quantity above 0; a fixed `price_per_sack` of 0 or more (at most R$ 100 bilhões); a delivery period whose end is not before its start. Without `number`, it gets the next one of the partner contracts' sequence when saved; with it, the typed one, trimmed"
    ),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per partner contract, sent again with every retry of the same request. For 7 days, the same key and body answer the partner contract the first request saved, and save nothing")),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the partner contract the first request saved, as it is now, or as it was registered for a caller without `partner_contract:read`; nothing is saved", body = PartnerContractBody),
        (status = 201, description = CONTRACT_SHAPE, body = PartnerContractBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in, or not a member's session (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:create`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The buyer, the product, or the harvest doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another partner contract, not removed, has the typed number, compared trimmed and without case (`partner_contract_number_in_use`, \"Já existe um contrato de sócio com o número {número}.\"), or a change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The seller is not a current sócio (`partner_contract_seller_not_shareholder`, \"Só um sócio cadastrado nas configurações pode ser o vendedor.\"), a product outside `Grain` (`product_not_grain`), a harvest of another crop (`harvest_crop_mismatch`), or invalid data (`invalid`, with `field`; the buyer as the seller: `buyer_id`, \"O comprador não pode ser o próprio vendedor.\"); the `Idempotency-Key` already saved a partner contract with another body, or one changed since for a caller without `partner_contract:read` (`idempotency_key_reused`), or that partner contract was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterPartnerContractBody>,
) -> Result<(StatusCode, Json<PartnerContractBody>), UseCaseError> {
    let response =
        RegisterPartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterPartnerContractRequest {
                    retry,
                    number: body.number,
                    seller_id: body.seller_id,
                    buyer_id: body.buyer_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    quantity: body.quantity,
                    price_per_sack: body.price_per_sack,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, self::body(&response.data, &response.labels)))
}

#[utoipa::path(
    get,
    path = "/partner-contracts",
    operation_id = "finance_partner_contract_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(PartnerContractListQuery),
    responses(
        (status = 200, description = "The company's partner contracts not removed, latest first (`created_at`, then `id`), without `loads`; `status` is `open` or `closed`; `number` finds the whole number, compared trimmed and without case (a blank one is ignored). `contract:read` does not grant it", body = PartnerContractListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:read`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PartnerContractListQuery>,
) -> Result<Json<PartnerContractListBody>, UseCaseError> {
    let response =
        ListPartnerContractsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListPartnerContractsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    status: query.status,
                    seller_id: query.seller_id,
                    buyer_id: query.buyer_id,
                    product_id: query.product_id,
                    harvest_id: query.harvest_id,
                    number: query.number,
                },
            )
            .await?;
    Ok(Json(PartnerContractListBody {
        data: response
            .data
            .iter()
            .map(|view| PartnerContractData::new(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/partner-contracts/next-number",
    operation_id = "finance_partner_contract_next_number",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The number a new partner contract would get now: the highest `NNN/AAAA` of the current year in Brasília time among the company's partner contracts, removed ones included, plus 1 (`001/AAAA` when there is none). Company contracts don't count. The number saved may be a later one if another contract takes it first", body = PartnerContractNumberBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:create`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn next_number(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<PartnerContractNumberBody>, UseCaseError> {
    let response = NextPartnerContractNumberUseCase::new(finance.repositories.clone())
        .handle(&actor, NextPartnerContractNumberRequest)
        .await?;
    Ok(Json(PartnerContractNumberBody {
        data: PartnerContractNumberData {
            number: response.data.as_str().to_string(),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/partner-contracts/sellers",
    operation_id = "finance_partner_contract_sellers",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "Every seller of a partner contract not removed, former sócios included, by name (a partner no longer found last, with `name` `null`); `is_shareholder` is whether he is still a sócio of the settings. The list filter's source", body = PartnerContractSellersBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:read`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn sellers(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<PartnerContractSellersBody>, UseCaseError> {
    let response =
        ListPartnerContractSellersUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, ListPartnerContractSellersRequest)
            .await?;
    Ok(Json(PartnerContractSellersBody {
        data: response
            .data
            .into_iter()
            .map(|seller| PartnerContractSellerData {
                partner_id: seller.partner_id,
                name: seller.name,
                is_shareholder: seller.is_shareholder,
            })
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/partner-contracts/eligible-sellers",
    operation_id = "finance_partner_contract_eligible_sellers",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The company's current sócios (the finance settings' sócios now) whose partner still exists, by name, with only `partner_id` and `name`: the sellers a new partner contract may have", body = EligibleSellersBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:create`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn eligible_sellers(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<EligibleSellersBody>, UseCaseError> {
    let response =
        ListEligibleSellersUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, ListEligibleSellersRequest)
            .await?;
    Ok(Json(EligibleSellersBody {
        data: response
            .data
            .into_iter()
            .map(|seller| EligibleSellerData {
                partner_id: seller.partner_id,
                name: seller.name,
            })
            .collect(),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LinkableQuery {
    /// The withdrawal, or the ticket whose withdrawal it is; exactly one of the two
    withdrawal_id: Option<Uuid>,
    ticket_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableWithdrawalData {
    id: Uuid,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    withdrawn_on: NaiveDate,
    quantity: i64,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    /// The partner contract it is linked to now
    #[schema(required = true)]
    partner_contract: Option<LinkableCurrentData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableCurrentData {
    id: Uuid,
    #[schema(example = "004/2026")]
    number: String,
    #[schema(example = "Contrato de sócio")]
    label: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableContractData {
    id: Uuid,
    #[schema(example = "004/2026")]
    number: String,
    #[schema(example = "Contrato de sócio")]
    label: &'static str,
    #[schema(required = true)]
    seller_name: Option<String>,
    #[schema(required = true)]
    buyer_name: Option<String>,
    #[schema(required = true)]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_name: Option<String>,
    /// Grams still to deliver (never below zero)
    to_deliver: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableData {
    withdrawal: LinkableWithdrawalData,
    contracts: Vec<LinkableContractData>,
    /// The load was reversed: nothing can be linked and `contracts` is empty
    reversed: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LinkableBody {
    data: LinkableData,
}

#[utoipa::path(
    get,
    path = "/partner-contracts/linkable",
    operation_id = "finance_partner_contract_linkable",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(LinkableQuery),
    responses(
        (status = 200, description = "The load and the open partner contracts it can be linked to (its producer is the seller, same product), for the link dialog. For the owner, `partner_contract:update` or `withdrawal:update`, who need not read contracts: it never carries the price, notes, attachments, quantity or delivered figure. A reversed load answers `contracts: []` and `reversed: true`", body = LinkableBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing both `partner_contract:update` and `withdrawal:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal, or no withdrawal for the ticket, in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Both or neither of `withdrawal_id` and `ticket_id` (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn linkable(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<LinkableQuery>,
) -> Result<Json<LinkableBody>, UseCaseError> {
    let response =
        LinkablePartnerContractsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                LinkablePartnerContractsRequest {
                    withdrawal_id: query.withdrawal_id,
                    ticket_id: query.ticket_id,
                },
            )
            .await?;
    let labels = &response.labels;
    let withdrawal = &response.withdrawal;
    Ok(Json(LinkableBody {
        data: LinkableData {
            withdrawal: LinkableWithdrawalData {
                id: withdrawal.id(),
                ticket_id: withdrawal.ticket_id(),
                ticket_scale_code: withdrawal
                    .ticket_id()
                    .and_then(|id| labels.ticket(id))
                    .map(str::to_string),
                withdrawn_on: withdrawal.withdrawn_on(),
                quantity: withdrawal.quantity(),
                harvest_id: withdrawal.harvest_id(),
                harvest_name: withdrawal
                    .harvest_id()
                    .and_then(|id| labels.harvest(id))
                    .map(str::to_string),
                partner_contract: withdrawal.partner_contract_id().and_then(|id| {
                    labels
                        .partner_contract_number(id)
                        .map(|number| LinkableCurrentData {
                            id,
                            number: number.to_string(),
                            label: LABEL,
                        })
                }),
            },
            contracts: response
                .contracts
                .iter()
                .map(|linkable| {
                    let contract = &linkable.contract;
                    LinkableContractData {
                        id: contract.id(),
                        number: contract.number().as_str().to_string(),
                        label: LABEL,
                        seller_name: labels.partner(contract.seller_id()).map(str::to_string),
                        buyer_name: labels.partner(contract.buyer_id()).map(str::to_string),
                        product_name: labels
                            .product(contract.product_id())
                            .map(|product| product.name.clone()),
                        harvest_name: labels.harvest(contract.harvest_id()).map(str::to_string),
                        to_deliver: linkable.to_deliver,
                    }
                })
                .collect(),
            reversed: response.reversed,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/partner-contracts/seller-balance",
    operation_id = "finance_partner_contract_seller_balance",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(SellerBalanceQuery),
    responses(
        (status = 200, description = "Advisory only, never enforced: the seller's stock balance of the product in the harvest (`balance`, grams, may be negative), what his other open partner contracts of that product and harvest still have to deliver (`open_to_deliver`, leaving out `exclude_id` when editing), and `available` (`balance - open_to_deliver`). `data` is `null` for a member without `stock_balance:read` (the owner always sees it), decided before any id is looked up", body = SellerBalanceBody),
        (status = 400, description = "Malformed or missing id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing both `partner_contract:create` and `partner_contract:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "With the figures visible: the seller, the product, the harvest, or `exclude_id` doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn seller_balance(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<SellerBalanceQuery>,
) -> Result<Json<SellerBalanceBody>, UseCaseError> {
    let response = PartnerContractSellerBalanceUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
    )
    .handle(
        &actor,
        PartnerContractSellerBalanceRequest {
            seller_id: query.seller_id,
            product_id: query.product_id,
            harvest_id: query.harvest_id,
            exclude_id: query.exclude_id,
        },
    )
    .await?;
    Ok(Json(SellerBalanceBody {
        data: response.data.map(|balance| SellerBalanceData {
            balance: balance.balance,
            open_to_deliver: balance.open_to_deliver,
            available: balance.available,
        }),
    }))
}

#[utoipa::path(
    get,
    path = "/partner-contracts/{id}",
    operation_id = "finance_partner_contract_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The partner contract's id")),
    responses(
        (status = 200, description = "The partner contract with its `loads` (each linked withdrawal: date, ticket and its scale code, quantity, harvest, `harvest_differs` when it is not the contract's harvest, and `fee_status`, the withdrawal's status, for information)", body = PartnerContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:read`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PartnerContractBody>, UseCaseError> {
    let response =
        GetPartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetPartnerContractRequest { id })
            .await?;
    Ok(body(&response.data, &response.labels))
}

#[utoipa::path(
    patch,
    path = "/partner-contracts/{id}",
    operation_id = "finance_partner_contract_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The partner contract's id")),
    request_body(
        content = UpdatePartnerContractBody,
        description = "`version` is the contract's current one; then only the fields that change. While open: the buyer (never the seller), the quantity (it may go below what is delivered), the price, the period, and the notes (`null` clears them). The number at any time, also on a closed contract, trimmed, never `null`. The seller never changes, and his leaving the sócios does not block an update"
    ),
    responses(
        (status = 200, description = "The partner contract, with its `loads`. An update that changes nothing writes nothing", body = PartnerContractBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company, or the new buyer doesn't exist in it (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version`, or at the same time (`conflict`), or the number is another partner contract's (`partner_contract_number_in_use`)", body = ErrorBody),
        (status = 422, description = "A term change on a closed contract (`partner_contract_closed`, \"O contrato está encerrado.\"), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePartnerContractBody>,
) -> Result<Json<PartnerContractBody>, UseCaseError> {
    let response =
        UpdatePartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdatePartnerContractRequest {
                    id,
                    version: body.version,
                    number: body.number,
                    buyer_id: body.buyer_id,
                    quantity: body.quantity,
                    price_per_sack: body.price_per_sack,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                },
            )
            .await?;
    Ok(self::body(&response.data, &response.labels))
}

#[utoipa::path(
    post,
    path = "/partner-contracts/{id}/close",
    operation_id = "finance_partner_contract_close",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The partner contract's id")),
    request_body(content = PartnerContractVersionBody, description = "The contract's current `version`"),
    responses(
        (status = 200, description = "The partner contract, closed (encerrado): it takes no new load link and keeps its links. Closing a closed contract changes nothing", body = PartnerContractBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<PartnerContractVersionBody>,
) -> Result<Json<PartnerContractBody>, UseCaseError> {
    let response =
        ClosePartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ClosePartnerContractRequest {
                    id,
                    version: body.version,
                },
            )
            .await?;
    Ok(self::body(&response.data, &response.labels))
}

#[utoipa::path(
    post,
    path = "/partner-contracts/{id}/reopen",
    operation_id = "finance_partner_contract_reopen",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The partner contract's id")),
    request_body(content = PartnerContractVersionBody, description = "The contract's current `version`"),
    responses(
        (status = 200, description = "The partner contract, open again. Reopening an open contract changes nothing", body = PartnerContractBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<PartnerContractVersionBody>,
) -> Result<Json<PartnerContractBody>, UseCaseError> {
    let response =
        ReopenPartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ReopenPartnerContractRequest {
                    id,
                    version: body.version,
                },
            )
            .await?;
    Ok(self::body(&response.data, &response.labels))
}

#[utoipa::path(
    delete,
    path = "/partner-contracts/{id}",
    operation_id = "finance_partner_contract_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner contract's id"),
        PartnerContractVersionQuery,
    ),
    responses(
        (status = 204, description = "Removed (soft): it leaves the lists, and its number may be typed again but is never suggested again"),
        (status = 400, description = "Malformed id or `version` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company, or already removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version`, or at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A load is linked to it (`partner_contract_has_loads`, \"Este contrato tem cargas ligadas. Encerre o contrato em vez de remover.\")", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<PartnerContractVersionQuery>,
) -> Result<StatusCode, UseCaseError> {
    let removed = RemovePartnerContractUseCase::new(finance.repositories.clone())
        .with_files(finance.file_storage.clone())
        .handle(
            &actor,
            RemovePartnerContractRequest {
                id,
                version: query.version,
            },
        )
        .await?
        .data;
    debug_assert!(removed.is_removed());
    Ok(StatusCode::NO_CONTENT)
}
