use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FiscalState;
use super::invoice::attachment;
use crate::application::usecases::number_voiding::download::DownloadVoidingRequest;
use crate::application::usecases::number_voiding::list::ListVoidingsRequest;
use crate::application::usecases::number_voiding::{PreviewVoidingRequest, VoidNumbersRequest};
use crate::enterprise::entities::number_voiding::NumberVoiding;
use crate::enterprise::value_objects::invoice::InvoiceOperation;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VoidNumbersBody {
    #[schema(minimum = 1, maximum = 999_999_999, example = 12)]
    first_number: i64,
    #[schema(minimum = 1, maximum = 999_999_999, example = 15)]
    last_number: i64,
    #[schema(
        min_length = 15,
        max_length = 255,
        example = "Números pulados na troca de sistema"
    )]
    reason: String,
    preview_sha256: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VoidingPreviewRequestBody {
    #[schema(minimum = 1, maximum = 999_999_999, example = 12)]
    first_number: i64,
    #[schema(minimum = 1, maximum = 999_999_999, example = 15)]
    last_number: i64,
    #[schema(
        min_length = 15,
        max_length = 255,
        example = "Números pulados na troca de sistema"
    )]
    reason: String,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct VoidingListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NumberVoidingData {
    id: Uuid,
    #[schema(example = "homologation")]
    environment: String,
    #[schema(example = 1)]
    series: i32,
    #[schema(example = 12)]
    first_number: i64,
    #[schema(example = 15)]
    last_number: i64,
    #[schema(example = 4)]
    count: i64,
    #[schema(example = "Números pulados na troca de sistema")]
    reason: String,
    #[schema(example = "registered")]
    status: String,
    late: bool,
    #[schema(required = true)]
    sent_by: Option<Uuid>,
    sent_at: DateTime<Utc>,
    #[schema(required = true, example = "141260000000102")]
    protocol: Option<String>,
    #[schema(required = true)]
    registered_at: Option<DateTime<Utc>>,
    #[schema(required = true, example = "102")]
    code: Option<String>,
    #[schema(required = true, example = "Inutilização de número homologado")]
    message: Option<String>,
}

impl NumberVoidingData {
    fn new(voiding: NumberVoiding) -> Self {
        let late = voiding.is_late(Utc::now());
        let (protocol, registered_at) = voiding
            .protocol
            .map(|protocol| (protocol.number, protocol.registered_at))
            .unzip();
        Self {
            id: voiding.id,
            environment: voiding.range.environment.as_str().to_string(),
            series: voiding.range.series,
            first_number: voiding.range.first,
            last_number: voiding.range.last,
            count: voiding.range.count(),
            reason: voiding.reason,
            status: voiding.status.as_str().to_string(),
            late,
            sent_by: voiding.sent_by,
            sent_at: voiding.sent_at,
            protocol,
            registered_at,
            code: voiding.code,
            message: voiding.message,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NumberVoidingBody {
    data: NumberVoidingData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NumberVoidingItemData {
    #[serde(flatten)]
    voiding: NumberVoidingData,
    #[schema(required = true, example = "Ana Souza")]
    sent_by_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NumberVoidingListBody {
    data: Vec<NumberVoidingItemData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VoidingNoteData {
    id: Uuid,
    #[schema(example = "12")]
    number: String,
    #[schema(required = true)]
    sale_id: Option<Uuid>,
    #[schema(required = true, example = "João da Silva")]
    recipient_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VoidingPreviewData {
    #[schema(example = "homologation")]
    environment: String,
    #[schema(example = 1)]
    series: i32,
    #[schema(example = 12)]
    first_number: i64,
    #[schema(example = 15)]
    last_number: i64,
    #[schema(example = 4)]
    count: i64,
    #[schema(example = 20)]
    next_number: i64,
    #[schema(example = "Números pulados na troca de sistema")]
    reason: String,
    rejected_notes: Vec<VoidingNoteData>,
    preview_sha256: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct VoidingPreviewBody {
    data: VoidingPreviewData,
}

#[utoipa::path(
    post,
    path = "/number-voidings",
    operation_id = "fiscal_number_void",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = VoidNumbersBody,
        description = "Asks SEFAZ to void (inutilizar) numbers of the profile's current series and environment that the system already passed, at most 10,000 at once. `reason` has 15 to 255 characters, only those of the official schema (from the space to `ÿ`). It can't be undone. `preview_sha256` is the one the preview answered: the numbers are voided only if they did not change since"
    ),
    responses(
        (status = 201, description = "The numbers voided at SEFAZ, with the protocol; each rejected note among them became `voided`", body = NumberVoidingBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 409, description = "The numbers changed after the preview, or can not be voided any more (`voiding_preview_changed`), or changed at the same time (`conflict`); nothing is sent", body = ErrorBody),
        (status = 422, description = "A number or a reason outside the limits (`invalid` on the field), a company whose document is a CPF (`voiding_needs_cnpj`), the production environment (`production_voiding_closed`, while it is closed), an incomplete profile (`fiscal_profile_incomplete`, `nfe_data_pending`), or SEFAZ refused it (`voiding_rejected`, with SEFAZ's message; the request is kept as refused)", body = ErrorBody),
        (status = 502, description = "SEFAZ could not be reached (`gateway_error`): the request stays `sending` and the 5-minute check settles it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<VoidNumbersBody>,
) -> Result<(StatusCode, Json<NumberVoidingBody>), UseCaseError> {
    let response = usecases
        .void_numbers
        .handle(
            &actor,
            VoidNumbersRequest {
                numbers: PreviewVoidingRequest {
                    first_number: body.first_number,
                    last_number: body.last_number,
                    reason: body.reason,
                },
                preview_sha256: body.preview_sha256,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(NumberVoidingBody {
            data: NumberVoidingData::new(response.data),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/number-voidings/preview",
    operation_id = "fiscal_number_void_preview",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = VoidingPreviewRequestBody,
        description = "Runs every check of the voiding without saving, signing, or calling SEFAZ"
    ),
    responses(
        (status = 200, description = "The series, environment and numbers as they would be sent, the rejected notes among them, and `preview_sha256`, to send with the voiding", body = VoidingPreviewBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:update` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "The voiding's own codes: `invalid`, `voiding_needs_cnpj`, `production_voiding_closed`, `numbers_not_skipped`, `numbers_in_use`, `numbers_already_voided`, `fiscal_profile_incomplete`, `nfe_data_pending`", body = ErrorBody),
        (status = 502, description = "finance or party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn preview(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<VoidingPreviewRequestBody>,
) -> Result<Json<VoidingPreviewBody>, UseCaseError> {
    let response = usecases
        .preview_voiding
        .handle(
            &actor,
            PreviewVoidingRequest {
                first_number: body.first_number,
                last_number: body.last_number,
                reason: body.reason,
            },
        )
        .await?;
    let range = response.voiding.range;
    Ok(Json(VoidingPreviewBody {
        data: VoidingPreviewData {
            environment: range.environment.as_str().to_string(),
            series: range.series,
            first_number: range.first,
            last_number: range.last,
            count: range.count(),
            next_number: response.next_number,
            reason: response.voiding.reason,
            rejected_notes: response
                .rejected
                .iter()
                .map(|invoice| VoidingNoteData {
                    id: invoice.id(),
                    number: invoice.number().to_string(),
                    sale_id: match invoice.operation() {
                        Some(InvoiceOperation::Sale(id)) => Some(id),
                        _ => None,
                    },
                    recipient_name: response.labels.recipient(invoice).map(str::to_string),
                })
                .collect(),
            preview_sha256: response.sha256,
        },
    }))
}

#[utoipa::path(
    get,
    path = "/number-voidings",
    operation_id = "fiscal_number_voiding_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(VoidingListQuery),
    responses(
        (status = 200, description = "The company's voidings, newest first (`status` sending, registered or rejected; `late` when SEFAZ has not answered for an hour)", body = NumberVoidingListBody),
        (status = 400, description = "Malformed parameters (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<VoidingListQuery>,
) -> Result<Json<NumberVoidingListBody>, UseCaseError> {
    let response = usecases
        .list_voidings
        .handle(
            &actor,
            ListVoidingsRequest {
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(NumberVoidingListBody {
        data: response
            .data
            .into_iter()
            .map(|voiding| NumberVoidingItemData {
                sent_by_name: voiding
                    .sent_by
                    .and_then(|id| response.senders.get(&id).cloned()),
                voiding: NumberVoidingData::new(voiding),
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/number-voidings/{id}/xml",
    operation_id = "fiscal_number_voiding_download",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The voiding's id")),
    responses(
        (status = 200, description = "The registered voiding's XML (`ProcInutNFe`)", content_type = "application/xml", body = String),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such voiding in the company, or not registered (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn xml(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let file = usecases
        .download_voiding
        .handle(&actor, DownloadVoidingRequest { id })
        .await?;
    Ok(attachment(&file.file_name, "application/xml", file.data))
}
