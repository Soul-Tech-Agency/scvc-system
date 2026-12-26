use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use shared_kernel::storage::OriginalName;
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::common::ProcurementState;
use crate::application::usecases::quote_file::attach::{
    AttachQuoteFileRequest, AttachQuoteFileUseCase,
};
use crate::application::usecases::quote_file::get_file::{
    GetQuoteFileRequest, GetQuoteFileResponse, GetQuoteFileUseCase,
};
use crate::application::usecases::quote_file::list::{
    ListQuoteFilesRequest, ListQuoteFilesUseCase,
};
use crate::application::usecases::quote_file::remove::{
    RemoveQuoteFileRequest, RemoveQuoteFileUseCase,
};
use crate::application::usecases::quote_file::{QuoteFileView, QuoteFilesResponse};
use crate::enterprise::value_objects::quote_file_kind::QuoteFileKind;

#[derive(Debug, Deserialize)]
pub struct FilesPath {
    id: Uuid,
    quote_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct FilePath {
    id: Uuid,
    quote_id: Uuid,
    file_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachQuoteFileBody {
    /// The file sent in parts with the purpose `procurement_quote_file`.
    upload_id: Uuid,
    /// The name the file had; kept only as `name`.
    #[schema(example = "orcamento.pdf")]
    file_name: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuoteFileKindData {
    Excel,
    Pdf,
    Photo,
    Word,
}

impl From<QuoteFileKind> for QuoteFileKindData {
    fn from(kind: QuoteFileKind) -> Self {
        match kind {
            QuoteFileKind::Excel => Self::Excel,
            QuoteFileKind::Pdf => Self::Pdf,
            QuoteFileKind::Photo => Self::Photo,
            QuoteFileKind::Word => Self::Word,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteFileDetailsData {
    kind: QuoteFileKindData,
    #[schema(example = "application/pdf")]
    content_type: String,
    uploaded_by: Uuid,
    #[schema(required = true, example = "Ana")]
    uploaded_by_name: Option<String>,
    uploaded_at: DateTime<Utc>,
    /// Whether the caller may remove it.
    removable: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteFileData {
    id: Uuid,
    #[schema(required = true, example = "orcamento.pdf")]
    name: Option<String>,
    size_bytes: i64,
    /// `null` for the assistant.
    #[schema(required = true)]
    details: Option<QuoteFileDetailsData>,
}

impl QuoteFileData {
    fn new(view: QuoteFileView, assistant: bool) -> Self {
        let file = view.file;
        Self {
            id: file.id,
            name: file
                .original_name
                .as_ref()
                .map(|name| name.as_str().to_string()),
            size_bytes: file.size_bytes,
            details: (!assistant).then(|| QuoteFileDetailsData {
                kind: file.kind.into(),
                content_type: file.content_type,
                uploaded_by: file.uploaded_by,
                uploaded_by_name: view.uploaded_by_name,
                uploaded_at: file.uploaded_at,
                removable: view.removable,
            }),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteFileBody {
    data: QuoteFileData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteFileListMeta {
    /// Whether the caller may send a file to the quote, but for the limit of 5.
    can_send: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct QuoteFileListBody {
    data: Vec<QuoteFileData>,
    meta: QuoteFileListMeta,
}

fn all(response: QuoteFilesResponse) -> Vec<QuoteFileData> {
    let assistant = response.assistant;
    response
        .data
        .into_iter()
        .map(|view| QuoteFileData::new(view, assistant))
        .collect()
}

#[utoipa::path(
    get,
    path = "/purchase-requests/{id}/quotes/{quote_id}/files",
    operation_id = "procurement_quote_file_list",
    tag = "procurement",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
    ),
    responses(
        (status = 200, description = "The quote's files not removed, in the order they were sent; `meta.can_send` says whether the caller may send one. The assistant gets only each file's `name` and `size_bytes`: `details` comes `null`", body = QuoteFileListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read` and `quote:read`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`); an integration key", body = ErrorBody),
        (status = 404, description = "No such request in the company, or no such quote in it (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<FilesPath>,
) -> Result<Json<QuoteFileListBody>, UseCaseError> {
    let response = ListQuoteFilesUseCase::new(procurement.quote_files.clone())
        .handle(
            &actor,
            ListQuoteFilesRequest {
                request_id: path.id,
                quote_id: path.quote_id,
            },
        )
        .await?;
    Ok(Json(QuoteFileListBody {
        meta: QuoteFileListMeta {
            can_send: response.can_send,
        },
        data: all(response),
    }))
}

#[utoipa::path(
    post,
    path = "/purchase-requests/{id}/quotes/{quote_id}/files",
    operation_id = "procurement_quote_file_send",
    tag = "procurement",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
    ),
    request_body(content = AttachQuoteFileBody, description = "The upload of a photo (JPG, PNG or WEBP, up to 10 MB), a PDF, a Word (DOCX) or an Excel (XLSX) file (up to 20 MB), told by their content. In any status but `canceled`; the request's `version` doesn't change"),
    responses(
        (status = 201, description = "The file, on the quote", body = QuoteFileBody),
        (status = 200, description = "The quote already has the same bytes: the file already there, nothing stored again", body = QuoteFileBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read`, `quote:read` and `quote:update` (or `quote:create` on a quote the caller registered): a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`); an integration key or the assistant", body = ErrorBody),
        (status = 404, description = "No such request in the company, no such quote in it, or no such upload of the caller (`not_found`, field `upload_id`)", body = ErrorBody),
        (status = 409, description = "The upload has parts missing (`upload_incomplete`) or is being attached (`upload_in_use`), or the quote was removed or the request canceled at the same time (`conflict`)", body = ErrorBody),
        (status = 410, description = "The upload expired or ended (`upload_expired`)", body = ErrorBody),
        (status = 422, description = "Another type, one with macros, or a photo that can't be read (`invalid` on `file`); an upload of another record (`invalid` on `upload_id`); bytes that don't match (`upload_corrupt`); 5 files already (`quote_file_limit`); the request is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn send(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<FilesPath>,
    ApiJson(body): ApiJson<AttachQuoteFileBody>,
) -> Result<Response, UseCaseError> {
    let response = AttachQuoteFileUseCase::new(
        procurement.quote_files.clone(),
        procurement.file_storage.clone(),
        procurement.uploads.clone(),
    )
    .handle(
        &actor,
        AttachQuoteFileRequest {
            request_id: path.id,
            quote_id: path.quote_id,
            upload_id: body.upload_id,
            original_name: body.file_name.as_deref().and_then(OriginalName::new),
        },
    )
    .await?;
    let status = if response.already_attached {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    let data = all(response.files)
        .pop()
        .ok_or(UseCaseError::NotFound("file"))?;
    Ok((status, Json(QuoteFileBody { data })).into_response())
}

/// Never by the name the file had. A photo opens in place; the others are only downloaded. With no
/// `Cache-Control` of its own, `app` answers `no-store`: the right to see the price can end.
fn file_response(response: GetQuoteFileResponse, preview: bool) -> Response {
    let data = &response.data;
    let (content_type, extension) = if preview {
        ("image/jpeg", "jpg")
    } else {
        (data.content_type.as_str(), data.extension())
    };
    let disposition = if data.kind == QuoteFileKind::Photo {
        "inline"
    } else {
        "attachment"
    };
    let number = response.request_number.to_string().replace('/', "-");
    let mut built = Response::builder()
        .header(header::CONTENT_TYPE, content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("{disposition}; filename=\"cotacao-{number}.{extension}\""),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    if disposition == "attachment" {
        built = built.header(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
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
    State(procurement): ProcurementState,
    actor: Actor,
    path: FilePath,
    preview: bool,
) -> Result<Response, UseCaseError> {
    let response = GetQuoteFileUseCase::new(
        procurement.quote_files.clone(),
        procurement.file_storage.clone(),
    )
    .handle(
        &actor,
        GetQuoteFileRequest {
            request_id: path.id,
            quote_id: path.quote_id,
            file_id: path.file_id,
            preview,
        },
    )
    .await?;
    Ok(file_response(response, preview))
}

#[utoipa::path(
    get,
    path = "/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}",
    operation_id = "procurement_quote_file_file",
    tag = "procurement",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 200, description = "The file as stored, with its `Content-Type`, `Content-Disposition` `inline` for a photo and `attachment` for the others (with `Content-Security-Policy: sandbox`), each with `filename=\"cotacao-<number>-<year>.<ext>\"`, and `Cache-Control: no-store`", content_type = "application/octet-stream"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read` and `quote:read`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`); an integration key or the assistant", body = ErrorBody),
        (status = 404, description = "No such request, quote or file, or the file was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn file(
    procurement: ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<FilePath>,
) -> Result<Response, UseCaseError> {
    serve(procurement, actor, path, false).await
}

#[utoipa::path(
    get,
    path = "/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}/preview",
    operation_id = "procurement_quote_file_preview",
    tag = "procurement",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 200, description = "A photo's preview: a JPEG of 320 px on the long side, with `Cache-Control: no-store`", content_type = "image/jpeg"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `purchase_request:read` and `quote:read`: a request that isn't of a task he is responsible for, or that doesn't exist (`forbidden`); an integration key or the assistant", body = ErrorBody),
        (status = 404, description = "No such request, quote or file, a removed file, or not a photo (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The file storage failed (`gateway`)", body = ErrorBody),
    )
)]
pub async fn preview(
    procurement: ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<FilePath>,
) -> Result<Response, UseCaseError> {
    serve(procurement, actor, path, true).await
}

#[utoipa::path(
    delete,
    path = "/purchase-requests/{id}/quotes/{quote_id}/files/{file_id}",
    operation_id = "procurement_quote_file_remove",
    tag = "procurement",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The request's id"),
        ("quote_id" = Uuid, Path, description = "The quote's id"),
        ("file_id" = Uuid, Path, description = "The file's id"),
    ),
    responses(
        (status = 204, description = "Removed for good: the file and its preview are deleted"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Without `quote:update` (who registered the quote removes only their own files, before the store is chosen): a file someone else sent, any file once the store is chosen, or a request that isn't of a task he is responsible for or that doesn't exist (`forbidden`); without `purchase_request:read` or `quote:read`; an integration key or the assistant", body = ErrorBody),
        (status = 404, description = "No such request, quote or file, or the file was already removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The request's status changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The request is canceled (`purchase_request_canceled`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(procurement): ProcurementState,
    actor: Actor,
    ApiPath(path): ApiPath<FilePath>,
) -> Result<StatusCode, UseCaseError> {
    RemoveQuoteFileUseCase::new(
        procurement.quote_files.clone(),
        procurement.file_storage.clone(),
    )
    .handle(
        &actor,
        RemoveQuoteFileRequest {
            request_id: path.id,
            quote_id: path.quote_id,
            file_id: path.file_id,
        },
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
