use axum::Json;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::storage::UploadPurpose;
use shared_kernel::{Actor, DomainError, PageMeta, UseCaseError};
use tokio::sync::mpsc;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use super::contract_attachment::{
    CHUNKS_IN_FLIGHT, ContractAttachmentBody, ContractAttachmentData, Upload, bad_request,
    file_response, forward, received, too_large, too_slow,
};
use super::shortfall_charge::ShortfallChargeData;
use super::staged_upload::{RequestUploads, StagedSource, Staging};
use crate::application::ports::ticket_directory::ServiceTicketInfo;
use crate::application::usecases::Labels;
use crate::application::usecases::contract_attachment::send::FileNameCell;
use crate::application::usecases::service_contract::attachment::{
    GetServiceAttachmentFileRequest, GetServiceAttachmentFileUseCase,
    RemoveServiceAttachmentRequest, RemoveServiceAttachmentUseCase, SendServiceAttachmentRequest,
    SendServiceAttachmentUseCase, system_name,
};
use crate::application::usecases::service_contract::close::{
    CloseServiceContractRequest, CloseServiceContractUseCase,
};
use crate::application::usecases::service_contract::get::{
    GetServiceContractRequest, GetServiceContractUseCase,
};
use crate::application::usecases::service_contract::link_list::{
    ListServiceTicketLinksRequest, ListServiceTicketLinksUseCase,
};
use crate::application::usecases::service_contract::link_register::{
    RegisterServiceTicketLinksRequest, RegisterServiceTicketLinksUseCase,
};
use crate::application::usecases::service_contract::link_remove::{
    RemoveServiceTicketLinkRequest, RemoveServiceTicketLinkUseCase,
};
use crate::application::usecases::service_contract::list::{
    ListServiceContractsRequest, ListServiceContractsUseCase,
};
use crate::application::usecases::service_contract::next_number::{
    NextServiceContractNumberRequest, NextServiceContractNumberUseCase,
};
use crate::application::usecases::service_contract::register::{
    RegisterServiceContractRequest, RegisterServiceContractUseCase, ServiceLineInput,
};
use crate::application::usecases::service_contract::remove::{
    RemoveServiceContractRequest, RemoveServiceContractUseCase,
};
use crate::application::usecases::service_contract::reopen::{
    ReopenServiceContractRequest, ReopenServiceContractUseCase,
};
use crate::application::usecases::service_contract::suggestions::{
    ServiceTicketSuggestionsRequest, ServiceTicketSuggestionsUseCase,
};
use crate::application::usecases::service_contract::update::{
    UpdateServiceContractRequest, UpdateServiceContractUseCase,
};
use crate::application::usecases::service_contract::{LinkView, ServiceContractView};
use crate::application::usecases::shortfall_charge as shortfall_views;
use crate::application::usecases::staged_upload::record_key;
use crate::enterprise::entities::service_contract::LABEL;
use crate::enterprise::entities::service_contract::ServiceContract;

type TradingField = Option<Option<serde_json::Value>>;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceLineBody {
    #[schema(example = "cleaning")]
    service_type: String,
    #[schema(example = "per_sack")]
    pricing: String,
    #[schema(example = 150)]
    price: i64,
    #[schema(value_type = Option<String>, example = "14")]
    base_moisture: Option<Decimal>,
}

impl ServiceLineBody {
    fn input(self) -> ServiceLineInput {
        ServiceLineInput {
            service_type: self.service_type,
            pricing: self.pricing,
            price: self.price,
            base_moisture: self.base_moisture,
        }
    }
}

macro_rules! trading_fields {
    ($name:ident { $($field:ident),+ $(,)? }) => {
        impl $name {
            fn trading_field(&self) -> Option<&'static str> {
                $(if self.$field.is_some() {
                    return Some(stringify!($field));
                })+
                None
            }
        }
    };
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterServiceContractBody {
    #[schema(example = "001/2026")]
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    #[schema(example = 60_000_000)]
    estimated_quantity: Option<i64>,
    #[schema(example = "net_before_discounts")]
    billing_basis: Option<String>,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(example = 30)]
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    #[schema(example = "2026-11-01")]
    delivery_from: NaiveDate,
    #[schema(example = "2026-12-31")]
    delivery_until: NaiveDate,
    notes: Option<String>,
    lines: Vec<ServiceLineBody>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    pricing: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    price_per_sack: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    premium: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    quantity: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    brokerage: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    quality_items: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    additional_buyer_ids: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    barter: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    on_fixation: TradingField,
}

trading_fields!(RegisterServiceContractBody {
    pricing,
    price_per_sack,
    premium,
    quantity,
    brokerage,
    quality_items,
    additional_buyer_ids,
    barter,
    on_fixation,
});

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateServiceContractBody {
    version: i64,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "CT-7781")]
    number: Option<Option<String>>,
    partner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    estimated_quantity: Option<Option<i64>>,
    billing_basis: Option<String>,
    payment_modality: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    payment_term_days: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    payment_due_on: Option<Option<NaiveDate>>,
    delivery_from: Option<NaiveDate>,
    delivery_until: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    lines: Option<Vec<ServiceLineBody>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    pricing: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    price_per_sack: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    premium: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    quantity: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    brokerage: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    quality_items: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    additional_buyer_ids: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    barter: TradingField,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Object>)]
    on_fixation: TradingField,
}

trading_fields!(UpdateServiceContractBody {
    pricing,
    price_per_sack,
    premium,
    quantity,
    brokerage,
    quality_items,
    additional_buyer_ids,
    barter,
    on_fixation,
});

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceContractReopenBody {
    version: i64,
    /// Why it is opened again, 10 to 5,000 characters. Required (422 `invalid` without it)
    reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceLineData {
    #[schema(example = "drying")]
    service_type: &'static str,
    #[schema(example = "per_sack_per_moisture_point")]
    pricing: &'static str,
    #[schema(example = 100)]
    price: i64,
    #[schema(required = true, example = "14")]
    base_moisture: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceFiguresData {
    billed_grams: i64,
    billed_amount: i64,
    received: i64,
    /// The part of `received` settled by an encontro de contas
    #[schema(required = false)]
    received_by_encontro: i64,
    open: i64,
    #[schema(required = true, example = "0.5")]
    progress: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FlaggedTicketData {
    ticket_id: Uuid,
    #[schema(example = "T-0042")]
    scale_code: String,
    statement_id: Uuid,
    #[schema(example = "ticket_changed_after_billing")]
    code: &'static str,
}

/// Grams: the linked tickets' measured final weight, what the client's withdrawals took with the
/// waiver, and the difference (signed: below 0 when more was waived than is measured now)
#[derive(Debug, Serialize, ToSchema)]
pub struct WaiverBalanceData {
    #[schema(example = 90_000_000)]
    measured_quantity: i64,
    #[schema(example = 60_000_000)]
    waived_quantity: i64,
    #[schema(example = 30_000_000)]
    remaining_quantity: i64,
    /// The last withdrawal date the waiver covers: `delivery_until` + 30 days, included
    #[schema(example = "2027-01-30")]
    until: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceContractData {
    id: Uuid,
    #[schema(example = "Contrato de prestação de serviço")]
    label: &'static str,
    #[schema(example = "001/2026")]
    number: String,
    #[schema(example = "open")]
    status: &'static str,
    partner_id: Uuid,
    #[schema(required = true, example = "Prado Cereais")]
    partner_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2026/27")]
    harvest_name: Option<String>,
    #[schema(required = true)]
    estimated_quantity: Option<i64>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    #[schema(example = "net_before_discounts")]
    billing_basis: &'static str,
    #[schema(example = "term")]
    payment_modality: &'static str,
    #[schema(required = true)]
    payment_term_days: Option<i32>,
    #[schema(required = true)]
    payment_due_on: Option<NaiveDate>,
    #[schema(required = true)]
    notes: Option<String>,
    lines: Vec<ServiceLineData>,
    signed: bool,
    figures: ServiceFiguresData,
    /// `get` and write answers only: the billed tickets changed after billing, among the first
    /// 1 000 billed links
    #[serde(skip_serializing_if = "Option::is_none")]
    flagged_tickets: Option<Vec<FlaggedTicketData>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    flagged_truncated: Option<bool>,
    /// `get` and write answers only: every signed copy, removed ones included, in the order sent
    #[serde(skip_serializing_if = "Option::is_none")]
    attachments: Option<Vec<ContractAttachmentData>>,
    /// Not in `list`: the withdrawal fee waiver's balance, computed on read
    #[serde(skip_serializing_if = "Option::is_none")]
    waiver_balance: Option<WaiverBalanceData>,
    /// Not in `list`: the number of the contract's pending waiver shortfall charges; they are
    /// listed by `GET /waiver-shortfall-charges` with `service_contract_id` and `status=pending`
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_shortfall_charges: Option<usize>,
    #[schema(required = true)]
    closed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    version: i64,
}

fn lines_of(contract: &ServiceContract) -> Vec<ServiceLineData> {
    contract
        .lines()
        .iter()
        .map(|line| ServiceLineData {
            service_type: line.service_type().as_str(),
            pricing: line.pricing().kind().as_str(),
            price: line.pricing().price(),
            base_moisture: line
                .pricing()
                .base_moisture()
                .map(|moisture| moisture.to_string()),
        })
        .collect()
}

impl ServiceContractData {
    fn new(view: &ServiceContractView, labels: &Labels) -> Self {
        let contract = &view.contract;
        let payment = contract.payment();
        let figures = view.figures;
        Self {
            id: contract.id(),
            label: LABEL,
            number: contract.number().as_str().to_string(),
            status: contract.status(),
            partner_id: contract.partner_id(),
            partner_name: labels.partner(contract.partner_id()).map(str::to_string),
            product_id: contract.product_id(),
            product_name: labels
                .product(contract.product_id())
                .map(|product| product.name.clone()),
            harvest_id: contract.harvest_id(),
            harvest_name: labels.harvest(contract.harvest_id()).map(str::to_string),
            estimated_quantity: contract.estimated_quantity(),
            delivery_from: contract.delivery_from(),
            delivery_until: contract.delivery_until(),
            billing_basis: contract.billing_basis().as_str(),
            payment_modality: payment.modality().as_str(),
            payment_term_days: payment.term_days(),
            payment_due_on: payment.due_on(),
            notes: contract.notes().map(str::to_string),
            lines: lines_of(contract),
            signed: view.signed,
            figures: ServiceFiguresData {
                billed_grams: figures.billed_grams,
                billed_amount: figures.billed_amount,
                received: figures.received,
                received_by_encontro: figures.received_by_encontro,
                open: figures.open,
                progress: figures
                    .progress
                    .map(|progress| progress.normalize().to_string()),
            },
            flagged_tickets: view.flagged.as_ref().map(|flagged| {
                flagged
                    .tickets
                    .iter()
                    .map(|ticket| FlaggedTicketData {
                        ticket_id: ticket.ticket_id,
                        scale_code: ticket.scale_code.clone(),
                        statement_id: ticket.statement_id,
                        code: "ticket_changed_after_billing",
                    })
                    .collect()
            }),
            flagged_truncated: view.flagged.as_ref().map(|flagged| flagged.truncated),
            attachments: view.attachments.as_ref().map(|attachments| {
                attachments
                    .iter()
                    .map(|attachment| {
                        ContractAttachmentData::new(
                            attachment,
                            system_name(contract, attachments, attachment),
                            &|id| labels.member(id).map(str::to_string),
                        )
                    })
                    .collect()
            }),
            waiver_balance: view.waiver.as_ref().map(|waiver| WaiverBalanceData {
                measured_quantity: waiver.measured,
                waived_quantity: waiver.waived,
                remaining_quantity: waiver.remaining(),
                until: waiver.until,
            }),
            pending_shortfall_charges: view.waiver.as_ref().map(|waiver| waiver.pending_charges),
            closed_at: contract.closed_at(),
            created_at: contract.created_at(),
            deleted_at: contract.deleted_at(),
            version: contract.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceContractBody {
    data: ServiceContractData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceContractListBody {
    data: Vec<ServiceContractData>,
    meta: PageMeta,
}

fn body(view: &ServiceContractView, labels: &Labels) -> Json<ServiceContractBody> {
    Json(ServiceContractBody {
        data: ServiceContractData::new(view, labels),
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ServiceContractListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    partner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "001/2026")]
    number: Option<String>,
    signed: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceContractNumberData {
    #[schema(example = "005/2026")]
    number: String,
    #[schema(example = "Contrato de prestação de serviço")]
    label: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceContractNumberBody {
    data: ServiceContractNumberData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketSummaryData {
    id: Uuid,
    #[schema(example = "T-0042")]
    scale_code: String,
    #[schema(example = 30_000)]
    net_weight_kg: i32,
    #[schema(required = true)]
    final_weight_grams: Option<i64>,
    second_weighing_at: DateTime<Utc>,
    /// The `measured_value` of each discount marked moisture, as decimal strings
    moisture_values: Vec<String>,
}

impl TicketSummaryData {
    fn of(ticket: &ServiceTicketInfo) -> Self {
        Self {
            id: ticket.id,
            scale_code: ticket.scale_code.clone(),
            net_weight_kg: ticket.net_weight_kg,
            final_weight_grams: ticket.final_weight_grams,
            second_weighing_at: ticket.second_weighing_at,
            moisture_values: ticket
                .moisture_values
                .iter()
                .map(|value| value.normalize().to_string())
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketLinkData {
    id: Uuid,
    ticket_id: Uuid,
    #[schema(required = true)]
    statement_id: Option<Uuid>,
    changed_after_billing: bool,
    created_at: DateTime<Utc>,
    /// `null` when `weighing` no longer finds the ticket
    #[schema(required = true)]
    ticket: Option<TicketSummaryData>,
}

impl ServiceTicketLinkData {
    fn of(view: &LinkView) -> Self {
        Self {
            id: view.link.id(),
            ticket_id: view.link.ticket_id(),
            statement_id: view.link.statement_id(),
            changed_after_billing: view.changed_after_billing,
            created_at: view.link.created_at(),
            ticket: view.ticket.as_ref().map(TicketSummaryData::of),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketLinkListBody {
    data: Vec<ServiceTicketLinkData>,
    meta: PageMeta,
}

/// A pending waiver shortfall charge the link reduced (ADR 0034 D15.3, Q-W15)
#[derive(Debug, Serialize, ToSchema)]
pub struct ReducedShortfallChargeData {
    id: Uuid,
    #[schema(example = 1_200_000)]
    quantity_before: i64,
    #[schema(example = 600_000)]
    quantity_after: i64,
    #[schema(example = "ticket_linked")]
    cause: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketLinksBody {
    data: Vec<ServiceTicketLinkData>,
    /// The client's pending waiver shortfall charges the new measured weight canceled; `[]` when
    /// none
    canceled_shortfall_charge_ids: Vec<Uuid>,
    /// The ones it reduced instead (at most one); `[]` when none
    reduced_shortfall_charges: Vec<ReducedShortfallChargeData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketLinkRemovedData {
    /// The pending waiver shortfall charge the unlink created; `null` when none
    #[schema(required = true)]
    shortfall_charge: Option<ShortfallChargeData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketLinkRemovedBody {
    data: ServiceTicketLinkRemovedData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterServiceTicketLinksBody {
    ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ServiceTicketLinkListQuery {
    billed: Option<bool>,
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ServiceTicketSuggestionsQuery {
    /// The opaque cursor of `next_cursor`
    after: Option<String>,
    #[param(minimum = 1, maximum = 100, example = 50)]
    limit: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceTicketSuggestionsBody {
    data: Vec<TicketSummaryData>,
    #[schema(required = true)]
    next_cursor: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketErrorDetail {
    #[schema(example = "ticket_not_linkable")]
    code: &'static str,
    message: String,
    /// Only on a per-ticket code
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    ticket_id: Option<Uuid>,
    /// An `invalid` names its field
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    field: Option<String>,
    /// A non-ticket error at a list position names its index
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    index: Option<usize>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TicketErrorBody {
    error: TicketErrorDetail,
}

/// A 422 of one ticket: the use case names its place in `ticket_ids`, the answer its id.
pub(super) fn ticket_error(error: UseCaseError, ticket_ids: &[Uuid]) -> Response {
    let UseCaseError::AtIndex { index, error } = error else {
        return error.into_response();
    };
    match (*error, ticket_ids.get(index)) {
        (UseCaseError::Domain(DomainError::Rule { code, message }), Some(ticket_id)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(TicketErrorBody {
                error: TicketErrorDetail {
                    code,
                    message,
                    ticket_id: Some(*ticket_id),
                    field: None,
                    index: None,
                },
            }),
        )
            .into_response(),
        (error, _) => error.at_index(index).into_response(),
    }
}

const CONTRACT_SHAPE: &str = "A service contract (contrato de prestação de serviço, ADR 0034): cleaning and drying of a client's grain, which stays the client's. `label` is always \"Contrato de prestação de serviço\"; `number` has its own sequence. Weights in grams, money in cents, moisture as decimal strings. `figures` are computed: `billed_grams` (each billed ticket's basis weight once), `billed_amount` (confirmed statements), `received` (settled on their receivables), `open`, and `progress` (billed over `estimated_quantity`, `null` without an estimate). A partner, product, or harvest no longer found has its name `null`";

#[utoipa::path(
    post,
    path = "/service-contracts",
    operation_id = "finance_service_contract_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterServiceContractBody,
        description = "The client (a partner of the company), a `Grain` product, a harvest of its crop, the period, the payment (`term` with days or a date, or `on_delivery`), the billing basis (default `net_before_discounts`), notes, and 1 or 2 lines (one per `service_type`; `per_sack_per_moisture_point` only for `drying`, with `base_moisture`). Without `number`, the next of the service contracts' own sequence is taken when saved. A trading field (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`), even `null`, is 422 on it; any other unknown field is 400. The company's first service contract ever also creates the categories \"Receita de limpeza\" and \"Receita de secagem\" if missing"
    ),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per service contract, sent again with every retry of the same request. For 7 days, the same key and body answer the service contract the first request saved, and save nothing")),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the service contract the first request saved, as it is now, or as it was registered for a caller without `service_contract:read`; nothing is saved", body = ServiceContractBody),
        (status = 201, description = CONTRACT_SHAPE, body = ServiceContractBody),
        (status = 400, description = "Malformed request or `Idempotency-Key`, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The client, the product, or the harvest doesn't exist in the company, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another service contract, not removed, has the typed number (`service_contract_number_in_use`, \"Já existe um contrato de serviço com o número {número}.\"), or the suggested number kept being taken (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data or a trading field (`invalid`, with `field`), a product outside `Grain` (`product_not_grain`), or a harvest of another crop (`harvest_crop_mismatch`); the `Idempotency-Key` already saved a service contract with another body, or one changed since for a caller without `service_contract:read` (`idempotency_key_reused`), or that service contract was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterServiceContractBody>,
) -> Result<(StatusCode, Json<ServiceContractBody>), UseCaseError> {
    let trading_field = body.trading_field();
    let response =
        RegisterServiceContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterServiceContractRequest {
                    retry,
                    number: body.number,
                    partner_id: body.partner_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    estimated_quantity: body.estimated_quantity,
                    billing_basis: body.billing_basis,
                    payment_modality: body.payment_modality,
                    payment_term_days: body.payment_term_days,
                    payment_due_on: body.payment_due_on,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                    lines: body.lines.into_iter().map(ServiceLineBody::input).collect(),
                    trading_field,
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
    path = "/service-contracts",
    operation_id = "finance_service_contract_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ServiceContractListQuery),
    responses(
        (status = 200, description = "The company's service contracts not removed, latest first (`created_at`, then `id`), with their names, lines, `signed`, and figures, without `flagged_tickets` and `attachments`; `status` is `open` or `closed`; `number` finds the whole number, trimmed and without case; `signed` filters by a signed copy not removed", body = ServiceContractListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or status (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ServiceContractListQuery>,
) -> Result<Json<ServiceContractListBody>, UseCaseError> {
    let response =
        ListServiceContractsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListServiceContractsRequest {
                    page: query.page,
                    per_page: query.per_page,
                    partner_id: query.partner_id,
                    product_id: query.product_id,
                    harvest_id: query.harvest_id,
                    status: query.status,
                    number: query.number,
                    signed: query.signed,
                },
            )
            .await?;
    Ok(Json(ServiceContractListBody {
        data: response
            .data
            .iter()
            .map(|view| ServiceContractData::new(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/service-contracts/next-number",
    operation_id = "finance_service_contract_next_number",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The suggestion for a new service contract's number: the highest `NNN/AAAA` of this year (Brasília) among the company's service contracts, removed ones included, plus 1, `001/{ano}` when there is none. Read-only: the number saved may be a later one", body = ServiceContractNumberBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn next_number(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<ServiceContractNumberBody>, UseCaseError> {
    let response = NextServiceContractNumberUseCase::new(finance.repositories.clone())
        .handle(&actor, NextServiceContractNumberRequest)
        .await?;
    Ok(Json(ServiceContractNumberBody {
        data: ServiceContractNumberData {
            number: response.data.as_str().to_string(),
            label: LABEL,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/service-contracts/{id}",
    operation_id = "finance_service_contract_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    responses(
        (status = 200, description = "The contract with its figures, its signed copies, and `flagged_tickets`: the billed tickets changed after billing (not found, no longer posted, or another basis weight), named by the scale code copied into the statement, among the first 1 000 billed links (`flagged_truncated` when it stopped early)", body = ServiceContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ServiceContractBody>, UseCaseError> {
    let response =
        GetServiceContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, GetServiceContractRequest { id })
            .await?;
    Ok(body(&response.data, &response.labels))
}

#[utoipa::path(
    patch,
    path = "/service-contracts/{id}",
    operation_id = "finance_service_contract_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    request_body(
        content = UpdateServiceContractBody,
        description = "`version` is the contract's current one; then only the fields that change (`null` clears the optional ones; `number` never `null`). `lines`, when sent, is the whole new set. The same trading-field and unknown-field rules as the register"
    ),
    responses(
        (status = 200, description = "The contract as saved. An update that changes nothing writes nothing", body = ServiceContractBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, a client, product or harvest not found, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version` (`conflict`), or the number is another service contract's (`service_contract_number_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data or a trading field (`invalid`, with `field`); on a closed contract, a changed field other than the number (`service_contract_closed`, with `field`); with a confirmed statement, a changed field other than the number, notes, `delivery_until`, `estimated_quantity` (`service_contract_billed`, with `field`); the client or the product with linked tickets (`service_contract_in_use`, with `field`); `product_not_grain`; `harvest_crop_mismatch`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateServiceContractBody>,
) -> Result<Json<ServiceContractBody>, UseCaseError> {
    let trading_field = body.trading_field();
    let response =
        UpdateServiceContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateServiceContractRequest {
                    id,
                    version: body.version,
                    number: body.number,
                    partner_id: body.partner_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    estimated_quantity: body.estimated_quantity,
                    billing_basis: body.billing_basis,
                    payment_modality: body.payment_modality,
                    payment_term_days: body.payment_term_days,
                    payment_due_on: body.payment_due_on,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                    lines: body
                        .lines
                        .map(|lines| lines.into_iter().map(ServiceLineBody::input).collect()),
                    trading_field,
                },
            )
            .await?;
    Ok(self::body(&response.data, &response.labels))
}

#[utoipa::path(
    post,
    path = "/service-contracts/{id}/close",
    operation_id = "finance_service_contract_close",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    responses(
        (status = 200, description = "The contract, closed: no new links or statements until reopened; its statements can still be reversed. Closing a closed contract changes nothing", body = ServiceContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ServiceContractBody>, UseCaseError> {
    let response =
        CloseServiceContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(&actor, CloseServiceContractRequest { id })
            .await?;
    Ok(body(&response.data, &response.labels))
}

#[utoipa::path(
    post,
    path = "/service-contracts/{id}/reopen",
    operation_id = "finance_service_contract_reopen",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    request_body(content = ServiceContractReopenBody, description = "The contract's current `version` and the reason"),
    responses(
        (status = 200, description = "The contract, open again (\"Reabrir contrato\"), with a new `version`; audited with who reopened and why. Nothing already written changes", body = ServiceContractBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The contract changed since `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reason out of 10 to 5,000 characters (`invalid`, `reason`), or the contract is not closed (`service_contract_open`, \"Este contrato de serviço já está aberto.\")", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ServiceContractReopenBody>,
) -> Result<Json<ServiceContractBody>, UseCaseError> {
    let response =
        ReopenServiceContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ReopenServiceContractRequest {
                    id,
                    version: body.version,
                    reason: body.reason.unwrap_or_default(),
                },
            )
            .await?;
    Ok(self::body(&response.data, &response.labels))
}

#[utoipa::path(
    delete,
    path = "/service-contracts/{id}",
    operation_id = "finance_service_contract_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    responses(
        (status = 200, description = "The contract with `deleted_at`; its signed copies are removed with it. Names and figures are not read", body = ServiceContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:delete` (`forbidden`), or, on a closed contract with signed copies, which are deleted with it, anyone but the owner in person", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, already removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The contract has linked tickets or statements, reversed ones included (`service_contract_in_use`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ServiceContractBody>, UseCaseError> {
    let response = RemoveServiceContractUseCase::new(
        finance.repositories.clone(),
        finance.file_storage.clone(),
    )
    .handle(&actor, RemoveServiceContractRequest { id })
    .await?;
    Ok(body(&response.data, &Labels::default()))
}

#[utoipa::path(
    get,
    path = "/service-contracts/{id}/tickets",
    operation_id = "finance_service_ticket_link_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id"), ServiceTicketLinkListQuery),
    responses(
        (status = 200, description = "The contract's linked tickets by when they were linked, with each ticket's summary (weights, moisture, weighing time; shown without `ticket:read`), its `statement_id`, and `changed_after_billing` (billed tickets only); `billed` filters by `statement_id` set or empty", body = ServiceTicketLinkListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link_list(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ServiceTicketLinkListQuery>,
) -> Result<Json<ServiceTicketLinkListBody>, UseCaseError> {
    let response =
        ListServiceTicketLinksUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ListServiceTicketLinksRequest {
                    service_contract_id: id,
                    billed: query.billed,
                    page: query.page,
                    per_page: query.per_page,
                },
            )
            .await?;
    Ok(Json(ServiceTicketLinkListBody {
        data: response
            .data
            .iter()
            .map(ServiceTicketLinkData::of)
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/service-contracts/{id}/tickets",
    operation_id = "finance_service_ticket_link_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    request_body(content = RegisterServiceTicketLinksBody, description = "1 to 500 ticket ids, all or none: each an inbound ticket of the company, not `third_party`, posted in the stock, of the client and of the contract's product, linked to no service contract"),
    responses(
        (status = 201, description = "The new links", body = ServiceTicketLinksBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time, such as the same ticket linked by another request (`conflict`)", body = ErrorBody),
        (status = 422, description = "The first refused ticket, with `error.ticket_id`: `ticket_not_linkable` (also another company's, a removed, and a nonexistent ticket, with identical bodies) or `ticket_already_linked`; a closed contract (`service_contract_closed`); 0 or more than 500 ids (`invalid` on `ticket_ids`)", body = TicketErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link_register(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterServiceTicketLinksBody>,
) -> Response {
    let result =
        RegisterServiceTicketLinksUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterServiceTicketLinksRequest {
                    service_contract_id: id,
                    ticket_ids: body.ticket_ids.clone(),
                },
            )
            .await;
    match result {
        Ok(response) => (
            StatusCode::CREATED,
            Json(ServiceTicketLinksBody {
                data: response
                    .data
                    .iter()
                    .map(ServiceTicketLinkData::of)
                    .collect(),
                canceled_shortfall_charge_ids: response.canceled_shortfall_charge_ids,
                reduced_shortfall_charges: response
                    .reduced_shortfall_charges
                    .iter()
                    .map(|reduction| ReducedShortfallChargeData {
                        id: reduction.charge_id,
                        quantity_before: reduction.quantity_before,
                        quantity_after: reduction.quantity_after,
                        cause: reduction.cause.as_str(),
                    })
                    .collect(),
            }),
        )
            .into_response(),
        Err(error) => ticket_error(error, &body.ticket_ids),
    }
}

#[utoipa::path(
    delete,
    path = "/service-contracts/{id}/tickets/{ticket_id}",
    operation_id = "finance_service_ticket_link_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The service contract's id"),
        ("ticket_id" = Uuid, Path, description = "The linked ticket's id"),
    ),
    responses(
        (status = 200, description = "The link is deleted; the ticket can be linked again. When the measured weight falls below what the client's withdrawals took with the waiver, the answer carries the pending waiver shortfall charge it created", body = ServiceTicketLinkRemovedBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, the ticket not linked to it, or a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "A change at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The ticket is on a confirmed statement (`ticket_billed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link_remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, ticket_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<ServiceTicketLinkRemovedBody>, UseCaseError> {
    let response = RemoveServiceTicketLinkUseCase::new(finance.repositories.clone())
        .handle(
            &actor,
            RemoveServiceTicketLinkRequest {
                service_contract_id: id,
                ticket_id,
            },
        )
        .await?;
    tracing::debug!(link_id = %response.data.id(), "service ticket unlinked");
    let shortfall_charge = match response.shortfall_charge {
        Some(charge) => {
            let (view, labels) = shortfall_views::view_one(
                &finance.repositories,
                &finance.ports,
                actor.company_id(),
                charge,
            )
            .await?;
            Some(ShortfallChargeData::new(&view, &labels, &actor))
        }
        None => None,
    };
    Ok(Json(ServiceTicketLinkRemovedBody {
        data: ServiceTicketLinkRemovedData { shortfall_charge },
    }))
}

#[utoipa::path(
    get,
    path = "/service-contracts/{id}/ticket-suggestions",
    operation_id = "finance_service_contract_ticket_suggestions",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id"), ServiceTicketSuggestionsQuery),
    responses(
        (status = 200, description = "The client's posted inbound tickets of the product, linked to no service contract, weighed in the contract's period (Brasília dates), by weighing time. A page may hold fewer than `limit`; `next_cursor` is `null` only at the end. Changes nothing", body = ServiceTicketSuggestionsBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "A malformed cursor (`invalid` on `after`) or a `limit` outside 1 to 100 (`invalid` on `limit`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn ticket_suggestions(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ServiceTicketSuggestionsQuery>,
) -> Result<Json<ServiceTicketSuggestionsBody>, UseCaseError> {
    let response =
        ServiceTicketSuggestionsUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                ServiceTicketSuggestionsRequest {
                    service_contract_id: id,
                    after: query.after,
                    limit: query.limit,
                },
            )
            .await?;
    Ok(Json(ServiceTicketSuggestionsBody {
        data: response.data.iter().map(TicketSummaryData::of).collect(),
        next_cursor: response.next_cursor,
    }))
}

#[utoipa::path(
    post,
    path = "/service-contracts/{id}/attachments",
    operation_id = "finance_service_contract_attachment_send",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The service contract's id")),
    request_body(
        content = super::contract_attachment::SendContractAttachmentForm,
        content_type = "multipart/form-data",
        description = "One part `file`: the signed copy, a PDF (up to 20 MB) or a photo (JPEG, PNG, or WebP, up to 10 MB), told apart by its bytes; its name is kept only as `original_name`. As `finance_contract_attachment_send`. A file sent in parts goes as the text parts `upload_id` and `file_name` in place of `file`"
    ),
    responses(
        (status = 200, description = "The same bytes are already attached and not removed: that attachment", body = ContractAttachmentBody),
        (status = 201, description = "The attachment, stored; the contract is now `signed`", body = ContractAttachmentBody),
        (status = 400, description = "Not a multipart form, an unknown part, a body cut midway, or a malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`), or an integration key", body = ErrorBody),
        (status = 404, description = "No such service contract in the company, removed, or a farm (`not_found`), or no such upload of the caller (`not_found` on `upload_id`)", body = ErrorBody),
        (status = 409, description = "The file named by `upload_id` is not whole yet (`upload_incomplete`) or is already being attached (`upload_in_use`)", body = ErrorBody),
        (status = 410, description = "The upload named by `upload_id` ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "Not a PDF or a photo, empty, above its kind's limit, or unreadable (`invalid` on `file`), or 10 attachments not removed (`attachment_limit`), both or neither of `file` and `upload_id` (`invalid` on `file`), an upload of another file or record (`invalid` on `upload_id`), or one whose bytes don't match (`upload_corrupt`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn attachment_send(
    State(finance): FinanceState,
    actor: Actor,
    staging: Staging,
    ApiPath(id): ApiPath<Uuid>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let uploads = RequestUploads::new(staging);
    let usecase = SendServiceAttachmentUseCase::new(
        finance.repositories.clone(),
        finance.ports.clone(),
        uploads.storage(finance.file_storage.clone()),
    );
    let permit = match usecase.authorize(&actor, id).await {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let Ok(mut multipart) = multipart else {
        return bad_request();
    };
    let staged = StagedSource {
        uploads: &uploads,
        actor: &actor,
        purpose: UploadPurpose::FinanceServiceContractAttachment,
        target: record_key(UploadPurpose::FinanceServiceContractAttachment, id),
    };
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let original_name = FileNameCell::default();
    let (result, (upload, claim)) = tokio::join!(
        usecase.handle(
            &actor,
            SendServiceAttachmentRequest {
                permit,
                body: received(receiver),
                original_name: original_name.clone(),
            },
        ),
        forward(&mut multipart, sender, &original_name, &staged),
    );
    if let Some(claim) = claim {
        claim.finish(result.is_ok()).await;
    }
    match (result, upload) {
        (Ok(response), _) => (
            if response.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            },
            Json(ContractAttachmentBody::of_view(&response.data)),
        )
            .into_response(),
        (Err(UseCaseError::Domain(error)), _) => UseCaseError::Domain(error).into_response(),
        (Err(_), Upload::Malformed) => bad_request(),
        (Err(_), Upload::TooLarge) => too_large(),
        (Err(_), Upload::TooSlow) => too_slow(),
        (Err(error), Upload::Finished) => error.into_response(),
    }
}

async fn serve(
    finance: FinanceState,
    actor: Actor,
    headers: &HeaderMap,
    contract_id: Uuid,
    attachment_id: Uuid,
    preview: bool,
) -> Result<Response, UseCaseError> {
    let State(finance) = finance;
    let response = GetServiceAttachmentFileUseCase::new(
        finance.repositories.clone(),
        finance.file_storage.clone(),
    )
    .handle(
        &actor,
        GetServiceAttachmentFileRequest {
            contract_id,
            attachment_id,
            preview,
        },
    )
    .await?;
    Ok(file_response(
        response,
        preview,
        headers.get(header::IF_NONE_MATCH),
    ))
}

#[utoipa::path(
    get,
    path = "/service-contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_service_contract_attachment_file",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The service contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with the headers of `finance_contract_attachment_file` and `filename=\"contrato-<número>-<n>.<ext>\"`", content_type = "application/octet-stream"),
        (status = 304, description = "`If-None-Match` holds the file's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or attachment in the company, removed, another contract's, or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn attachment_file(
    finance: FinanceState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(finance, actor, &headers, id, attachment_id, false).await
}

#[utoipa::path(
    get,
    path = "/service-contracts/{id}/attachments/{attachment_id}/preview",
    operation_id = "finance_service_contract_attachment_preview",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The service contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side", content_type = "image/jpeg"),
        (status = 304, description = "`If-None-Match` holds the preview's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or attachment, removed, another contract's, a PDF (no preview), or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn attachment_preview(
    finance: FinanceState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(finance, actor, &headers, id, attachment_id, true).await
}

#[utoipa::path(
    delete,
    path = "/service-contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_service_contract_attachment_remove",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The service contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 204, description = "Removed for good: its file and preview are deleted; it stays in the contract's `attachments` with who removed it and when"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `service_contract:update` (`forbidden`), an integration key, or, on a closed contract, anyone but the owner in person", body = ErrorBody),
        (status = 404, description = "No such contract or attachment in the company, already removed, or a farm (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn attachment_remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    RemoveServiceAttachmentUseCase::new(finance.repositories.clone(), finance.file_storage.clone())
        .handle(
            &actor,
            RemoveServiceAttachmentRequest {
                contract_id: id,
                attachment_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
