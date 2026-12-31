use std::collections::HashMap;
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::extract::multipart::{Field, Multipart, MultipartError, MultipartRejection};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde::Serialize;
use shared_kernel::http::{ApiPath, ErrorBody, error_response};
use shared_kernel::storage::{ByteStream, DOCUMENT_LIMIT, MediaType, OriginalName, UploadPurpose};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tokio::sync::mpsc;
use tokio::time::Instant;
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::FinanceState;
use super::staged_upload::{
    RequestClaim, RequestUploads, StagedFields, StagedSource, Staging, UPLOAD_ID_PART, one_file,
};
use crate::application::usecases::Labels;
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract_attachment::get_file::{
    AttachmentView, GetContractAttachmentFileRequest, GetContractAttachmentFileResponse,
    GetContractAttachmentFileUseCase,
};
use crate::application::usecases::contract_attachment::remove::{
    RemoveContractAttachmentRequest, RemoveContractAttachmentUseCase,
};
use crate::application::usecases::contract_attachment::send::{
    FileNameCell, SendContractAttachmentRequest, SendContractAttachmentUseCase,
};
use crate::application::usecases::staged_upload::record_key;
use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractFileType, position_of,
};

pub const BODY_LIMIT: usize = 21 * 1024 * 1024;
const FILE_PART: &str = "file";
pub(super) const CHUNKS_IN_FLIGHT: usize = 4;
const RATE_WINDOW: Duration = Duration::from_secs(30);
pub(super) const PART_TIMEOUT: Duration = Duration::from_secs(30);
const MIN_BYTES_PER_WINDOW: u64 = 36 * 1024 * 30;
pub(super) const CACHE_CONTROL: &str = "private, no-cache";
pub(super) const NOSNIFF: &str = "nosniff";
const SANDBOX: &str = "sandbox";

#[derive(Debug, Serialize, ToSchema)]
pub struct AttachmentMemberData {
    user_id: Uuid,
    #[schema(required = true, example = "Ana")]
    name: Option<String>,
}

impl AttachmentMemberData {
    pub(super) fn new(user_id: Uuid, name_of: &impl Fn(Uuid) -> Option<String>) -> Self {
        Self {
            user_id,
            name: name_of(user_id),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractAttachmentData {
    id: Uuid,
    #[schema(example = "document")]
    kind: String,
    #[schema(example = "application/pdf")]
    content_type: String,
    #[schema(example = 482_113)]
    size_bytes: i64,
    #[schema(example = "contrato-004-2026-1.pdf")]
    file_name: String,
    /// The name the sent file had (ADR 0016 D14): new uploads only, `null` for older ones and
    /// once removed; never in a header
    #[schema(required = true)]
    original_name: Option<String>,
    uploaded_by: AttachmentMemberData,
    uploaded_at: DateTime<Utc>,
    #[schema(required = true)]
    removed_by: Option<AttachmentMemberData>,
    #[schema(required = true)]
    removed_at: Option<DateTime<Utc>>,
}

impl ContractAttachmentData {
    pub(super) fn new(
        attachment: &ContractAttachment,
        file_name: String,
        name_of: &impl Fn(Uuid) -> Option<String>,
    ) -> Self {
        let removal = attachment.removal();
        Self {
            id: attachment.id(),
            kind: attachment.kind().as_str().to_string(),
            content_type: attachment.content_type().to_string(),
            size_bytes: attachment.size_bytes(),
            file_name,
            original_name: attachment
                .original_name()
                .map(|name| name.as_str().to_string()),
            uploaded_by: AttachmentMemberData::new(attachment.uploaded_by(), name_of),
            uploaded_at: attachment.uploaded_at(),
            removed_by: removal
                .map(|removal| AttachmentMemberData::new(removal.removed_by, name_of)),
            removed_at: removal.map(|removal| removal.removed_at),
        }
    }

    pub(super) fn of_view(view: &AttachmentView) -> Self {
        let names: &HashMap<Uuid, String> = &view.names;
        Self::new(&view.attachment, view.file_name.clone(), &|id| {
            names.get(&id).cloned()
        })
    }

    pub fn all(view: &ContractView, labels: &Labels) -> Vec<Self> {
        let number = view.contract.number();
        view.attachments
            .iter()
            .map(|attachment| {
                Self::new(
                    attachment,
                    attachment.file_name(number, position_of(&view.attachments, attachment.id())),
                    &|id| labels.member(id).map(str::to_string),
                )
            })
            .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractAttachmentBody {
    data: ContractAttachmentData,
}

impl ContractAttachmentBody {
    pub(super) fn of_view(view: &AttachmentView) -> Self {
        Self {
            data: ContractAttachmentData::of_view(view),
        }
    }
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct SendContractAttachmentForm {
    /// Required without `upload_id`; never both
    #[schema(value_type = Option<String>, format = Binary)]
    file: Option<Vec<u8>>,
    /// The file sent in parts, in place of `file`; `file_name` goes with it
    upload_id: Option<Uuid>,
    /// The original name of the file sent in parts
    #[schema(max_length = 255)]
    file_name: Option<String>,
}

pub(super) enum Upload {
    Finished,
    Malformed,
    TooLarge,
    TooSlow,
}

pub(super) struct Throughput {
    window_start: Instant,
    bytes: u64,
}

impl Throughput {
    pub(super) fn new() -> Self {
        Self {
            window_start: Instant::now(),
            bytes: 0,
        }
    }

    pub(super) fn deadline(&self) -> Instant {
        self.window_start + RATE_WINDOW
    }

    pub(super) fn keeps_up(&mut self, received: usize) -> bool {
        self.bytes += received as u64;
        let now = Instant::now();
        if now < self.deadline() {
            return true;
        }
        if self.bytes < MIN_BYTES_PER_WINDOW {
            return false;
        }
        self.window_start = now;
        self.bytes = 0;
        true
    }
}

pub(super) fn stopped() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Unexpected(
        "the upload's body stopped".into(),
    ))
}

pub(super) fn ended(error: &MultipartError) -> Upload {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        Upload::TooLarge
    } else {
        Upload::Malformed
    }
}

pub(super) async fn next_part(multipart: &mut Multipart) -> Result<Option<Field<'_>>, Upload> {
    match tokio::time::timeout(PART_TIMEOUT, multipart.next_field()).await {
        Ok(Ok(field)) => Ok(field),
        Ok(Err(error)) => Err(ended(&error)),
        Err(_) => Err(Upload::TooSlow),
    }
}

async fn refuse(sender: &mpsc::Sender<Result<Bytes, UseCaseError>>, upload: Upload) -> Upload {
    let _ = sender.send(Err(stopped())).await;
    upload
}

pub(super) async fn forward(
    multipart: &mut Multipart,
    sender: mpsc::Sender<Result<Bytes, UseCaseError>>,
    original_name: &FileNameCell,
    staged: &StagedSource<'_>,
) -> (Upload, Option<RequestClaim>) {
    let mut fields = StagedFields::default();
    let field = loop {
        let field = match next_part(multipart).await {
            Ok(Some(field)) => field,
            Ok(None) => {
                if !staged.uploads.taken() {
                    return (refuse(&sender, Upload::Malformed).await, None);
                }
                return match staged.forward(&fields, &sender, original_name).await {
                    Ok(claim) => (Upload::Finished, claim),
                    Err(upload) => (refuse(&sender, upload).await, None),
                };
            }
            Err(upload) => return (refuse(&sender, upload).await, None),
        };
        if field.name() == Some(FILE_PART) {
            if fields.upload_id.is_some() {
                let _ = sender.send(Err(one_file())).await;
                return (Upload::Finished, None);
            }
            if !fields.is_empty() {
                return (refuse(&sender, Upload::Malformed).await, None);
            }
            break field;
        }
        let read = if staged.uploads.taken() {
            fields.read(field).await
        } else {
            Err(Upload::Malformed)
        };
        if let Err(upload) = read {
            return (refuse(&sender, upload).await, None);
        }
    };
    *original_name
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) =
        field.file_name().and_then(OriginalName::new);
    if let Some(end) = stream_file(field, &sender).await {
        return (end, None);
    }
    let upload = match next_part(multipart).await {
        Ok(None) => Upload::Finished,
        Ok(Some(field)) if staged.uploads.taken() && field.name() == Some(UPLOAD_ID_PART) => {
            let _ = sender.send(Err(one_file())).await;
            Upload::Finished
        }
        Ok(Some(_)) => refuse(&sender, Upload::Malformed).await,
        Err(upload) => refuse(&sender, upload).await,
    };
    (upload, None)
}

/// Streams the `file` part to the use case; `Some` when the upload ends there.
async fn stream_file(
    mut field: Field<'_>,
    sender: &mpsc::Sender<Result<Bytes, UseCaseError>>,
) -> Option<Upload> {
    let mut throughput = Throughput::new();
    loop {
        let next = tokio::select! {
            _ = sender.closed() => return Some(Upload::Finished),
            next = tokio::time::timeout_at(throughput.deadline(), field.chunk()) => next,
        };
        let (item, end) = match next {
            Err(_) if throughput.keeps_up(0) => continue,
            Err(_) => (Err(stopped()), Some(Upload::TooSlow)),
            Ok(Ok(None)) => return None,
            Ok(Err(error)) => (Err(stopped()), Some(ended(&error))),
            Ok(Ok(Some(chunk))) if throughput.keeps_up(chunk.len()) => (Ok(chunk), None),
            Ok(Ok(Some(_))) => (Err(stopped()), Some(Upload::TooSlow)),
        };
        if sender.send(item).await.is_err() {
            return Some(end.unwrap_or(Upload::Finished));
        }
        if end.is_some() {
            return end;
        }
    }
}

pub(super) fn received(receiver: mpsc::Receiver<Result<Bytes, UseCaseError>>) -> ByteStream {
    futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|item| (item, receiver))
    })
    .boxed()
}

pub(super) fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

pub(super) fn too_slow() -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "timeout",
        "A requisição demorou demais. Tente novamente em instantes.",
    )
}

pub(super) fn too_large() -> Response {
    MediaType::Pdf.check_size(DOCUMENT_LIMIT + 1).map_or_else(
        |error| UseCaseError::from(error).into_response(),
        |()| bad_request(),
    )
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/attachments",
    operation_id = "finance_contract_attachment_send",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body(
        content = SendContractAttachmentForm,
        content_type = "multipart/form-data",
        description = "One part `file`: the signed copy, a PDF (up to 20 MB) or a photo (JPEG, PNG, or WebP, up to 10 MB), told apart by its bytes; its sent type is ignored, and its name is kept only as `original_name` (never in a key, a path, a header, or a log). One file per request. A file sent in parts goes as the text parts `upload_id` and `file_name` in place of `file`"
    ),
    responses(
        (status = 200, description = "The same bytes are already attached to the contract and not removed: that attachment, and nothing new is stored", body = ContractAttachmentBody),
        (status = 201, description = "The attachment, stored (a photo with its preview); the contract is now `signed`", body = ContractAttachmentBody),
        (status = 400, description = "Not a multipart form, an unknown part, a body cut midway, or a malformed id (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`), or an integration key", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`), or no such upload of the caller (`not_found` on `upload_id`)", body = ErrorBody),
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
    let usecase = SendContractAttachmentUseCase::new(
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
        purpose: UploadPurpose::FinanceContractAttachment,
        target: record_key(UploadPurpose::FinanceContractAttachment, id),
    };
    let (sender, receiver) = mpsc::channel(CHUNKS_IN_FLIGHT);
    let original_name = FileNameCell::default();
    let (result, (upload, claim)) = tokio::join!(
        usecase.handle(
            &actor,
            SendContractAttachmentRequest {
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
            Json(ContractAttachmentBody {
                data: ContractAttachmentData::of_view(&response.data),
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

pub(super) fn etag(attachment: &ContractAttachment, preview: bool) -> String {
    if preview {
        format!("\"{}-preview\"", attachment.sha256())
    } else {
        format!("\"{}\"", attachment.sha256())
    }
}

pub(super) fn already_held(if_none_match: Option<&HeaderValue>, etag: &str) -> bool {
    let Some(Ok(tags)) = if_none_match.map(HeaderValue::to_str) else {
        return false;
    };
    tags.split(',')
        .map(str::trim)
        .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
}

pub(super) fn file_response(
    response: GetContractAttachmentFileResponse,
    preview: bool,
    if_none_match: Option<&HeaderValue>,
) -> Response {
    let etag = etag(&response.data, preview);
    if already_held(if_none_match, &etag) {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .header(header::CACHE_CONTROL, CACHE_CONTROL)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    let file_type = response.data.file_type();
    let (content_type, disposition) = if preview {
        let stem = response
            .file_name
            .rsplit_once('.')
            .map_or(response.file_name.as_str(), |(stem, _)| stem);
        ("image/jpeg", format!("inline; filename=\"{stem}.jpg\""))
    } else {
        let mode = match file_type {
            ContractFileType::Pdf => "attachment",
            ContractFileType::Jpeg | ContractFileType::Png | ContractFileType::Webp => "inline",
        };
        (
            file_type.mime(),
            format!("{mode}; filename=\"{}\"", response.file_name),
        )
    };
    let mut built = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CACHE_CONTROL, CACHE_CONTROL)
        .header(header::ETAG, etag)
        .header(header::X_CONTENT_TYPE_OPTIONS, NOSNIFF);
    if !preview && file_type == ContractFileType::Pdf {
        built = built.header(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(SANDBOX),
        );
    }
    if let Some(size_bytes) = response.file.size_bytes {
        built = built.header(header::CONTENT_LENGTH, size_bytes);
    }
    built
        .body(Body::from_stream(response.file.body))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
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
    let response = GetContractAttachmentFileUseCase::new(
        finance.repositories.clone(),
        finance.file_storage.clone(),
    )
    .handle(
        &actor,
        GetContractAttachmentFileRequest {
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
    path = "/contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_contract_attachment_file",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with the `Content-Type` read from its bytes when it was sent, `Content-Disposition` `attachment` for a PDF (with `Content-Security-Policy: sandbox`) or `inline` for a photo, each with `filename=\"contrato-<número>-<n>.<ext>\"`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-cache`, and `ETag` (the file's SHA-256)", content_type = "application/octet-stream"),
        (status = 304, description = "`If-None-Match` holds the file's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or attachment in the company (a removed contract still answers), the attachment was removed, or it is another contract's (`not_found`)", body = ErrorBody),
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
    path = "/contracts/{id}/attachments/{attachment_id}/preview",
    operation_id = "finance_contract_attachment_preview",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side, with `X-Content-Type-Options: nosniff`, `Cache-Control: private, no-cache`, and `ETag`", content_type = "image/jpeg"),
        (status = 304, description = "`If-None-Match` holds the preview's `ETag`: no body"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract or attachment (a removed contract still answers), the attachment was removed, another contract's, or a PDF, which has no preview (`not_found`)", body = ErrorBody),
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
    delete,
    path = "/contracts/{id}/attachments/{attachment_id}",
    operation_id = "finance_contract_attachment_remove",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The contract's id"),
        ("attachment_id" = Uuid, Path, description = "The attachment's id"),
    ),
    responses(
        (status = 204, description = "Removed for good: its file and preview are deleted; it stays in the contract's `attachments` with who removed it and when"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`), an integration key, or, on a closed contract, anyone but the owner in person", body = ErrorBody),
        (status = 404, description = "With `contract:update`, no such contract or attachment in the company (a removed contract still answers), or the attachment was already removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath((id, attachment_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    RemoveContractAttachmentUseCase::new(
        finance.repositories.clone(),
        finance.file_storage.clone(),
    )
    .handle(
        &actor,
        RemoveContractAttachmentRequest {
            contract_id: id,
            attachment_id,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_that_keeps_up_with_the_floor_ends_before_the_route_time_limit() {
        let slowest = (DOCUMENT_LIMIT).div_ceil(MIN_BYTES_PER_WINDOW) * RATE_WINDOW.as_secs();

        assert!(slowest <= 10 * 60, "{slowest}");
        assert!(slowest + 90 >= 9 * 60, "{slowest}");
    }

    #[test]
    fn the_body_takes_a_pdf_and_the_multiparts_own_bytes() {
        assert!(BODY_LIMIT as u64 > DOCUMENT_LIMIT);
        assert_eq!(BODY_LIMIT, 21 * 1024 * 1024);
    }

    #[tokio::test(start_paused = true)]
    async fn a_body_that_keeps_up_passes_and_a_slow_one_stops() {
        let mut fast = Throughput::new();
        let mut slow = Throughput::new();

        tokio::time::advance(RATE_WINDOW).await;

        assert!(fast.keeps_up(MIN_BYTES_PER_WINDOW as usize));
        assert!(!slow.keeps_up(MIN_BYTES_PER_WINDOW as usize - 1));
        assert!(fast.keeps_up(10));
        tokio::time::advance(RATE_WINDOW).await;
        assert!(!fast.keeps_up(0));
    }

    #[test]
    fn a_body_past_the_route_limit_answers_the_pdfs_size_message() {
        assert_eq!(too_large().status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}
