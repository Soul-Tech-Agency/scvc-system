use axum::Json;
use axum::extract::State;
use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::storage::UploadPurpose;
use shared_kernel::{Actor, UseCaseError};
use tokio::sync::mpsc;
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use super::contract_attachment::{
    AttachmentMemberData, CHUNKS_IN_FLIGHT, Upload, bad_request, file_response, forward, received,
    too_large, too_slow,
};
use super::staged_upload::{RequestUploads, StagedSource, Staging};
use crate::application::usecases::contract_attachment::send::FileNameCell;
use crate::application::usecases::partner_contract::attachment::PartnerAttachmentView;
use crate::application::usecases::partner_contract::attachment::get_file::{
    GetPartnerAttachmentFileRequest, GetPartnerAttachmentFileUseCase,
};
use crate::application::usecases::partner_contract::attachment::name_load::{
    NamePartnerAttachmentLoadRequest, NamePartnerAttachmentLoadUseCase,
};
use crate::application::usecases::partner_contract::attachment::remove::{
    RemovePartnerAttachmentRequest, RemovePartnerAttachmentUseCase,
};
use crate::application::usecases::partner_contract::attachment::send::{
    SendPartnerAttachmentRequest, SendPartnerAttachmentUseCase,
};
use crate::application::usecases::staged_upload::record_key;

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractAttachmentData {
    id: Uuid,
    #[schema(example = "document")]
    kind: String,
    #[schema(example = "application/pdf")]
    content_type: String,
    #[schema(example = 482_113)]
    size_bytes: i64,
    #[schema(example = "contrato-socio-004-2026-1.pdf")]
    file_name: String,
    /// The load the file covers; kept after the load is unlinked, as history
    #[schema(required = true)]
    withdrawal_id: Option<Uuid>,
    /// The load's ticket code, whether or not the load is still linked to the contract
    #[schema(required = true, example = "000123")]
    withdrawal_ticket_scale_code: Option<String>,
    /// Whether that load is still linked to this contract; `null` without a load
    #[schema(required = true)]
    withdrawal_linked: Option<bool>,
    uploaded_by: AttachmentMemberData,
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    removed_by: Option<AttachmentMemberData>,
    #[schema(required = true)]
    removed_at: Option<DateTime<Utc>>,
}

impl PartnerContractAttachmentData {
    pub fn of_view(view: &PartnerAttachmentView) -> Self {
        let attachment = &view.attachment;
        let file = attachment.file();
        let removal = attachment.removal();
        let name_of = |id: Uuid| view.names.get(&id).cloned();
        Self {
            id: attachment.id(),
            kind: file.kind().as_str().to_string(),
            content_type: file.content_type().to_string(),
            size_bytes: file.size_bytes(),
            file_name: view.file_name.clone(),
            withdrawal_id: attachment.withdrawal_id(),
            withdrawal_ticket_scale_code: view.withdrawal_ticket_scale_code.clone(),
            withdrawal_linked: view.withdrawal_linked,
            uploaded_by: AttachmentMemberData::new(file.uploaded_by(), &name_of),
            uploaded_at: file.uploaded_at(),
            removed_by: removal
                .map(|removal| AttachmentMemberData::new(removal.removed_by, &name_of)),
            removed_at: removal.map(|removal| removal.removed_at),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerContractAttachmentBody {
    data: PartnerContractAttachmentData,
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SendPartnerContractAttachmentForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NameLoadBody {
    /// The load the file covers, linked to this contract; `null` clears it
    #[schema(required = true)]
    #[serde(deserialize_with = "required_nullable")]
    withdrawal_id: Option<Uuid>,
}

/// With `deserialize_with`, serde refuses a missing field instead of reading it as `null`.
fn required_nullable<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Uuid>, D::Error> {
    Option::<Uuid>::deserialize(deserializer)
}

#[utoipa::path(
    post,
    path = "/partner-contracts/{id}/attachments",
    operation_id = "finance_partner_contract_attachment_send",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The partner contract's id")),
    request_body(
        content = SendPartnerContractAttachmentForm,
        content_type = "multipart/form-data",
        description = "One part `file`: the sócio's note or signed copy, a PDF (up to 20 MB) or a photo (JPEG, PNG, or WebP, up to 10 MB), told apart by its bytes; its name and type are ignored and never kept. One file per request; set its load afterwards with `PATCH`"
    ),
    responses(
        (status = 200, description = "The same bytes are already attached to the contract and not removed: that attachment, and nothing new is stored", body = PartnerContractAttachmentBody),
        (status = 201, description = "The attachment, stored (a photo with its preview). A closed contract takes files too", body = PartnerContractAttachmentBody),
        (status = 400, description = "Not a multipart form, an unknown part, a body cut midway, or a malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, an integration key, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract in the company, or it was removed (`not_found`), or no such upload of the caller (`not_found` on `upload_id`)", body = ErrorBody),
        (status = 409, description = "The file named by `upload_id` is not whole yet (`upload_incomplete`) or is already being attached (`upload_in_use`)", body = ErrorBody),
        (status = 410, description = "The upload named by `upload_id` ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "Not a PDF or a photo, empty, above its kind's limit, or a photo that can't be read (`invalid` on `file`), or the contract already has 10 attachments not removed (`attachment_limit`), both or neither of `file` and `upload_id` (`invalid` on `file`), an upload of another file or record (`invalid` on `upload_id`), or one whose bytes don't match (`upload_corrupt`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn send(
    State(finance): FinanceState,
    actor: Actor,
    staging: Staging,
    ApiPath(id): ApiPath<Uuid>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let uploads = RequestUploads::new(staging);
    let usecase = SendPartnerAttachmentUseCase::new(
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
        purpose: UploadPurpose::FinancePartnerContractAttachment,
        target: record_key(UploadPurpose::FinancePartnerContractAttachment, id),
    };
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let discarded_name = FileNameCell::default();
    let (result, (upload, claim)) = tokio::join!(
        usecase.handle(
            &actor,
            SendPartnerAttachmentRequest {
                permit,
                body: received(receiver),
            },
        ),
        forward(&mut multipart, sender, &discarded_name, &staged),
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
            Json(PartnerContractAttachmentBody {
                data: PartnerContractAttachmentData::of_view(&response.data),
            }),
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
    State(finance): FinanceState,
    actor: Actor,
    headers: &HeaderMap,
    contract_id: Uuid,
    attachment_id: Uuid,
    preview: bool,
) -> Result<Response, UseCaseError> {
    let response = GetPartnerAttachmentFileUseCase::new(
        finance.repositories.clone(),
        finance.file_storage.clone(),
    )
    .handle(
        &actor,
        GetPartnerAttachmentFileRequest {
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
    path = "/partner-contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_partner_contract_attachment_file",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with the `Content-Type` read from its bytes when it was sent, `Content-Disposition` `attachment` for a PDF (with `Content-Security-Policy: sandbox`) or `inline` for a photo, each with `filename=\"contrato-socio-<número>-<n>.<ext>\"`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-cache`, and `ETag` (the file's SHA-256)", content_type = "application/octet-stream"),
        (status = 304, description = "`If-None-Match` holds the file's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:read`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract or attachment in the company, removed, or another contract's (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn file(
    finance: FinanceState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(finance, actor, &headers, id, attachment_id, false).await
}

#[utoipa::path(
    get,
    path = "/partner-contracts/{id}/attachments/{attachment_id}/preview",
    operation_id = "finance_partner_contract_attachment_preview",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side, with `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-cache`, and `ETag`", content_type = "image/jpeg"),
        (status = 304, description = "`If-None-Match` holds the preview's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:read`, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract or attachment, removed, another contract's, or a PDF, which has no preview (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn preview(
    finance: FinanceState,
    actor: Actor,
    headers: HeaderMap,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Response, UseCaseError> {
    serve(finance, actor, &headers, id, attachment_id, true).await
}

#[utoipa::path(
    patch,
    path = "/partner-contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_partner_contract_attachment_update",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    request_body(content = NameLoadBody, description = "The load the file covers (linked to this contract), or `null` to clear it. The field is required"),
    responses(
        (status = 200, description = "The attachment with its load. Setting the load it already has changes nothing and audits nothing", body = PartnerContractAttachmentBody),
        (status = 400, description = "Malformed request, a missing or unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, an integration key, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract, attachment (removed or another contract's) or withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "The withdrawal is not linked to this contract (`invalid` on `withdrawal_id`, \"Esta carga não está ligada a este contrato.\")", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<NameLoadBody>,
) -> Result<Json<PartnerContractAttachmentBody>, UseCaseError> {
    let view =
        NamePartnerAttachmentLoadUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                NamePartnerAttachmentLoadRequest {
                    contract_id: id,
                    attachment_id,
                    withdrawal_id: body.withdrawal_id,
                },
            )
            .await?;
    Ok(Json(PartnerContractAttachmentBody {
        data: PartnerContractAttachmentData::of_view(&view),
    }))
}

#[utoipa::path(
    delete,
    path = "/partner-contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_partner_contract_attachment_remove",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 204, description = "Removed for good: its file and preview are deleted; it stays in the contract's `attachments` with who removed it and when. Also on a closed contract"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update`, an integration key, or an assistant connection (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner contract or attachment in the company, or already removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    RemovePartnerAttachmentUseCase::new(finance.repositories.clone(), finance.file_storage.clone())
        .handle(
            &actor,
            RemovePartnerAttachmentRequest {
                contract_id: id,
                attachment_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
